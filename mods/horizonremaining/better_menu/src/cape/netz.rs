//! Puts the fine picture on the cape's back. The cape is already built, by the game or by a mod
//! that lets it flow; here its back faces are cut along the tiles of the photo and given those.

use std::cell::RefCell;

/// Where a cape under construction starts: its vertices' number, and who wears it.
struct Bau {
    ab: usize,
    wer: (u32, usize),
}
thread_local!(static STAPEL: RefCell<Vec<Bau>> = const { RefCell::new(Vec::new()) });
/// The game starts to build `wer`'s cape behind `ab` vertices.
pub fn beginnt(ab: usize, wer: (u32, usize)) {
    STAPEL.with_borrow_mut(|s| {
        // Only the same cape can be inside; anything else is left over from a build that broke off.
        if s.last().is_some_and(|b| b.wer != wer) || s.len() > 8 {
            s.clear();
        }
        s.push(Bau { ab, wer });
    });
}
/// It is built: where it starts, for the outermost building alone. An older cape mod asks the game
/// again from within, and shapes the cape only after that.
pub fn fertig() -> Option<usize> {
    STAPEL.with_borrow_mut(|s| s.pop().filter(|_| s.is_empty()).map(|b| b.ab))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punkt {
    /// The vertex it came from.
    pub aus: usize,
    pub ort: [f32; 3],
    pub uv: [f32; 2],
    pub normale: [f32; 3],
}
/// A rectangle of the texture sheet: u0, v0, u1, v1.
pub type Platz = [f32; 4];

/// `punkte` are faces of four; `grund` is where the cape's own picture lies, `kacheln` the six
/// tiles of the photo.
pub fn fein(punkte: &[Punkt], grund: Platz, kacheln: &[Platz; 6]) -> Vec<Punkt> {
    let je = [(grund[2] - grund[0]) / 64.0, (grund[3] - grund[1]) / 32.0];
    let mut aus = Vec::with_capacity(punkte.len() + 32);
    for f in punkte.chunks(4) {
        let t: Vec<[f32; 2]> = f.iter().map(|p| [(p.uv[0] - grund[0]) / je[0], (p.uv[1] - grund[1]) / je[1]]).collect();
        let grenze = |a: usize| (t.iter().map(|t| t[a]).fold(f32::MAX, f32::min), t.iter().map(|t| t[a]).fold(f32::MIN, f32::max));
        let ((u0, u1), (v0, v1)) = (grenze(0), grenze(1));
        const E: f32 = 0.02;
        let hinten = f.len() == 4 && u0 > 1.0 - E && u1 < 11.0 + E && v0 > 1.0 - E && v1 < 17.0 + E && u1 - u0 > E && v1 - v0 > E;
        // Which corner is where; they have to be the four of a rectangle.
        let lage: Vec<[bool; 2]> = t.iter().map(|t| [t[0] > (u0 + u1) / 2.0, t[1] > (v0 + v1) / 2.0]).collect();
        let ecke = |r: bool, u: bool| lage.iter().position(|l| *l == [r, u]);
        let (true, Some(a), Some(b), Some(c), Some(d)) = (hinten, ecke(false, false), ecke(true, false), ecke(false, true), ecke(true, true)) else {
            aus.extend_from_slice(f);
            continue;
        };
        let misch = |s: f32, t: f32, w: &dyn Fn(&Punkt) -> [f32; 3]| -> [f32; 3] {
            let (a, b, c, d) = (w(&f[a]), w(&f[b]), w(&f[c]), w(&f[d]));
            std::array::from_fn(|k| (a[k] * (1.0 - s) + b[k] * s) * (1.0 - t) + (c[k] * (1.0 - s) + d[k] * s) * t)
        };
        let schnitte = |von: f32, bis: f32, an: &[f32]| -> Vec<f32> {
            let innen = an.iter().copied().filter(|s| *s > von + E && *s < bis - E);
            std::iter::once(von).chain(innen).chain([bis]).collect()
        };
        let us = schnitte(u0, u1, &[6.0]);
        let vs = schnitte(v0, v1, &[1.0 + 16.0 / 3.0, 1.0 + 32.0 / 3.0]);
        for v in vs.windows(2) {
            for u in us.windows(2) {
                let spalte = usize::from((u[0] + u[1]) / 2.0 > 6.0);
                let zeile = ((((v[0] + v[1]) / 2.0 - 1.0) / 16.0 * 3.0) as usize).min(2);
                let k = kacheln[zeile * 2 + spalte];
                for (n, l) in lage.iter().enumerate() {
                    let (x, y) = (u[usize::from(l[0])], v[usize::from(l[1])]);
                    let (s, t) = ((x - u0) / (u1 - u0), (y - v0) / (v1 - v0));
                    // A tile is 60 of 64 wide; a hair in from its edge.
                    let tx = ((x - 1.0 - 5.0 * spalte as f32) * 12.0).clamp(0.05, 59.95) / 64.0;
                    let ty = ((y - 1.0) * 12.0 - 64.0 * zeile as f32).clamp(0.05, 63.95) / 64.0;
                    aus.push(Punkt {
                        aus: f[n].aus,
                        ort: misch(s, t, &|p| p.ort),
                        normale: misch(s, t, &|p| p.normale),
                        uv: [k[0] + (k[2] - k[0]) * tx, k[1] + (k[3] - k[1]) * ty],
                    });
                }
            }
        }
    }
    aus
}
