//! `GuiGraphicsExtractor.blitSprite` for sprites with `gui.scaling`: Horizon's own draw of a
//! sprite always stretches it.
use crate::json::J;
use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scaling {
    Stretch,
    Tile { size: [i32; 2] },
    /// Borders: left, top, right, bottom.
    Nine { size: [i32; 2], border: [i32; 4], stretch: bool },
}

thread_local!(static KNOWN: RefCell<HashMap<String, Scaling>> = RefCell::default());

/// A resource reload.
pub fn forget() {
    KNOWN.with_borrow_mut(HashMap::clear);
}

fn parse(text: &str) -> Option<Scaling> {
    let j = J::parse(text).ok()?;
    let s = j.get("gui")?.get("scaling")?;
    let int = |j: &J, k: &str| j.get(k).and_then(J::i32);
    let size = || Some([int(s, "width").filter(|n| *n > 0)?, int(s, "height").filter(|n| *n > 0)?]);
    match s.get("type").and_then(J::str)? {
        "tile" => Some(Scaling::Tile { size: size()? }),
        "nine_slice" => {
            let b = s.get("border")?;
            let side = |k| int(b, k).unwrap_or(0);
            let border = b.i32().map_or_else(|| ["left", "top", "right", "bottom"].map(side), |n| [n; 4]);
            let size = size()?;
            if border[0] + border[2] >= size[0] || border[1] + border[3] >= size[1] {
                return None;
            }
            let stretch = s.get("stretch_inner").and_then(J::bool).unwrap_or(false);
            Some(Scaling::Nine { size, border, stretch })
        }
        _ => None,
    }
}

/// The scaling a sprite's `.mcmeta` asks for.
fn scaling(sprite: &str) -> Scaling {
    if let Some(s) = KNOWN.with_borrow(|k| k.get(sprite).copied()) {
        return s;
    }
    let (ns, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
    let read = |h: &dyn ClientHost| {
        let file = Identifier::from_parts(ns, &format!("textures/gui/sprites/{path}.png.mcmeta")).ok()?;
        String::from_utf8(h.resource(PackType::ClientResources, &file)?).ok()
    };
    // Without a host nothing was read, so nothing is remembered.
    let Some(text) = crate::cx::host(read) else { return Scaling::Stretch };
    let s = text.and_then(|t| parse(&t)).unwrap_or(Scaling::Stretch);
    KNOWN.with_borrow_mut(|k| k.insert(sprite.to_owned(), s));
    s
}

/// A part of a sprite and where it goes, both x, y, w, h.
type Part = ([i32; 4], [i32; 4]);

/// `blitTiledSprite`: copies of `src` over `at`, the last ones cut.
fn tiles(out: &mut Vec<Part>, src: [i32; 4], at: [i32; 4]) {
    if at[2] <= 0 || at[3] <= 0 || src[2] <= 0 || src[3] <= 0 {
        return;
    }
    for dx in (0..at[2]).step_by(src[2] as usize) {
        let w = src[2].min(at[2] - dx);
        for dy in (0..at[3]).step_by(src[3] as usize) {
            let h = src[3].min(at[3] - dy);
            out.push(([src[0], src[1], w, h], [at[0] + dx, at[1] + dy, w, h]));
        }
    }
}

/// `blitNineSlicedSprite`.
fn nine([sw, sh]: [i32; 2], border: [i32; 4], stretch: bool, [x, y, w, h]: [i32; 4]) -> Vec<Part> {
    let mut out = Vec::new();
    let (l, r) = (border[0].min(w / 2), border[2].min(w / 2));
    let (t, b) = (border[1].min(h / 2), border[3].min(h / 2));
    // Each axis: source start and length, target start and length, and if it is an inner one.
    let axis = |s: i32, d: i32, from: i32, a: i32, z: i32| {
        if s == d {
            vec![(0, s, from, d, false)]
        } else {
            vec![(0, a, from, a, false), (a, s - a - z, from + a, d - a - z, true), (s - z, z, from + d - z, z, false)]
        }
    };
    for (v, vh, dy, dh, iy) in axis(sh, h, y, t, b) {
        for (u, uw, dx, dw, ix) in axis(sw, w, x, l, r) {
            let (src, at) = ([u, v, uw, vh], [dx, dy, dw, dh]);
            if (ix || iy) && !stretch {
                tiles(&mut out, src, at);
            } else if [uw, vh, dw, dh].iter().all(|n| *n > 0) {
                out.push((src, at));
            }
        }
    }
    out
}

/// The draws of a sprite over a rectangle.
pub fn draws(sprite: &str, at: [i32; 4], color: u32) -> Vec<GuiDraw> {
    let one = |[x, y, w, h]: [i32; 4], region| GuiDraw::Sprite {
        sprite: sprite.to_owned().into(),
        x,
        y,
        w,
        h,
        region,
        color,
        blend: Blend::Textured,
    };
    let (size, parts) = match scaling(sprite) {
        Scaling::Stretch => return vec![one(at, None)],
        Scaling::Tile { size } => {
            let mut parts = Vec::new();
            tiles(&mut parts, [0, 0, size[0], size[1]], at);
            (size, parts)
        }
        Scaling::Nine { size, border, stretch } => (size, nine(size, border, stretch, at)),
    };
    let mut out = Vec::new();
    for (src, at) in parts {
        let region = Some([size[0], size[1], src[0], src[1]]);
        if src[2..] == at[2..] {
            out.push(one(at, region));
            continue;
        }
        let k = [at[2] as f32 / src[2] as f32, at[3] as f32 / src[3] as f32];
        out.push(GuiDraw::Push(vec![PoseOp::Translate(at[0] as f32, at[1] as f32), PoseOp::Scale(k[0], k[1])]));
        out.push(one([0, 0, src[2], src[3]], region));
        out.push(GuiDraw::Pop);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata() {
        let card = r#"{"gui":{"scaling":{"type":"nine_slice","width":24,"height":24,"border":{"top":8,"bottom":15,"left":8,"right":8},"stretch_inner":true}}}"#;
        assert_eq!(parse(card), Some(Scaling::Nine { size: [24, 24], border: [8, 8, 8, 15], stretch: true }));
        // Borders that meet leave no centre.
        let met = r#"{"gui":{"scaling":{"type":"nine_slice","width":16,"height":16,"border":8}}}"#;
        assert_eq!(parse(met), None);
    }

    #[test]
    fn slices_cover_the_rectangle_once() {
        for stretch in [true, false] {
            for at in [[3, 5, 130, 42], [0, 0, 24, 60], [0, 0, 24, 24], [1, 1, 9, 7]] {
                let area: i32 = nine([24, 24], [8, 8, 8, 8], stretch, at).iter().map(|p| p.1[2] * p.1[3]).sum();
                assert_eq!(area, at[2] * at[3], "{at:?}");
            }
        }
    }
}
