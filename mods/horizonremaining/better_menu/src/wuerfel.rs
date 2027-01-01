//! Der Spieler aus kleinen Würfeln: beim Betreten einer Welt setzt er sich zusammen, beim
//! Verlassen zerfällt er. Jeder Würfel trägt genau sein Stück vom Skin.
use crate::figuren::Lage;
use crate::szene::{P3, weich, zufall};
use std::sync::LazyLock;

/// Kantenlänge eines Würfels in Texeln.
const KANTE: i32 = 2;
/// Größe eines Texels in Blöcken, wie das Spiel seine Spieler zeichnet.
const TEXEL: f32 = 0.9375 / 16.0;
/// Wie lange Zusammensetzen und Zerfallen dauern.
pub const AUFBAU: f32 = 1.85;

/// Eine Seite: Ecken oben links, oben rechts, unten rechts, unten links; dazu das Stück vom Skin
/// in Skin-Pixeln (links, oben, rechts, unten).
#[derive(Clone, Copy)]
pub struct Seite {
    pub ecken: [P3; 4],
    pub skin: [f32; 4],
}
struct Wuerfel {
    mitte: P3,
    kopf: bool,
    seiten: Vec<Seite>,
}

fn baue(schmal: bool) -> Vec<Wuerfel> {
    let b = if schmal { 3 } else { 4 };
    let bf = b as f32;
    let mut alle = Vec::new();
    for (von, gr, [u, v], [u2, v2], dick) in [
        ([-4.0, -8.0, -4.0], [8, 8, 8], [0, 0], [32, 0], 0.5),
        ([-4.0, 0.0, -2.0], [8, 12, 4], [16, 16], [16, 32], 0.25),
        ([-4.0 - bf, 0.0, -2.0], [b, 12, 4], [40, 16], [40, 32], 0.25),
        ([4.0, 0.0, -2.0], [b, 12, 4], [32, 48], [48, 48], 0.25),
        ([-3.95, 12.0, -2.0], [4, 12, 4], [0, 16], [0, 32], 0.25),
        ([-0.05, 12.0, -2.0], [4, 12, 4], [16, 48], [0, 48], 0.25),
    ] {
        let [w, h, d] = gr;
        let stufen = |n: i32| (0..n).step_by(KANTE as usize).map(move |a| (a, (a + KANTE).min(n)));
        for (x0, x1) in stufen(w) {
            for (y0, y1) in stufen(h) {
                for (z0, z1) in stufen(d) {
                    // Die sechs Seiten: Lage im Kasten, ob sie außen liegt, und wo ihr Stück im Skin steht.
                    let seiten: [([[i32; 3]; 4], P3, bool, [i32; 4]); 6] = [
                        ([[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], [0.0, 0.0, -1.0], z0 == 0, [d + x0, d + y0, d + x1, d + y1]),
                        ([[x1, y0, z1], [x0, y0, z1], [x0, y1, z1], [x1, y1, z1]], [0.0, 0.0, 1.0], z1 == d, [2 * d + 2 * w - x1, d + y0, 2 * d + 2 * w - x0, d + y1]),
                        ([[x0, y0, z1], [x0, y0, z0], [x0, y1, z0], [x0, y1, z1]], [-1.0, 0.0, 0.0], x0 == 0, [d - z1, d + y0, d - z0, d + y1]),
                        ([[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]], [1.0, 0.0, 0.0], x1 == w, [d + w + z0, d + y0, d + w + z1, d + y1]),
                        ([[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], [0.0, -1.0, 0.0], y0 == 0, [d + x0, d - z1, d + x1, d - z0]),
                        ([[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], [0.0, 1.0, 0.0], y1 == h, [d + w + x0, d - z0, d + w + x1, d - z1]),
                    ];
                    let Some(muster) = seiten.iter().find(|s| s.2).map(|s| s.3) else { continue };
                    let ort = |p: [i32; 3]| -> P3 { std::array::from_fn(|i| von[i] + p[i] as f32) };
                    let auf = |[a, b, c, e]: [i32; 4], [u, v]: [i32; 2]| [(u + a) as f32, (v + b) as f32, (u + c) as f32, (v + e) as f32];
                    let mut fertig = Vec::new();
                    for (e, n, aussen, bild) in seiten {
                        if !aussen {
                            // Innen hat der Skin nichts: dort steht die Farbe des Nachbarpixels.
                            let [a, b, _, _] = auf(muster, [u, v]);
                            fertig.push(Seite { ecken: e.map(ort), skin: [a + 0.3, b + 0.3, a + 0.7, b + 0.7] });
                            continue;
                        }
                        fertig.push(Seite { ecken: e.map(ort), skin: auf(bild, [u, v]) });
                        let m: P3 = std::array::from_fn(|i| von[i] + gr[i] as f32 / 2.0);
                        // Die zweite Schicht des Skins liegt ein wenig weiter außen.
                        fertig.push(Seite {
                            ecken: e.map(ort).map(|p| std::array::from_fn(|i| p[i] + n[i] * dick + if n[i] == 0.0 { (p[i] - m[i]) / (gr[i] as f32 / 2.0) * dick } else { 0.0 })),
                            skin: auf(bild, [u2, v2]),
                        });
                    }
                    let mitte = std::array::from_fn(|i| von[i] + ([x0, y0, z0][i] + [x1, y1, z1][i]) as f32 / 2.0);
                    alle.push(Wuerfel { mitte, kopf: von[1] < 0.0, seiten: fertig });
                }
            }
        }
    }
    alle
}

static BREIT: LazyLock<Vec<Wuerfel>> = LazyLock::new(|| baue(false));
static SCHMAL: LazyLock<Vec<Wuerfel>> = LazyLock::new(|| baue(true));

/// Alle Seiten zur Zeit `t`, in Blöcken: Ursprung zwischen den Füßen, y nach oben, der Blick geht
/// nach +z. `kopf` dreht den Kopf (Gier und Nick im Bogenmaß, wie im Modell des Spiels).
pub fn seiten(schmal: bool, t: f32, zerfaellt: bool, kopf: [f32; 2], aus: &mut dyn FnMut(Seite)) {
    let dreher = Lage::drehen(1, kopf[0]).mal(Lage::drehen(0, kopf[1]));
    for (i, w) in if schmal { SCHMAL.iter() } else { BREIT.iter() }.enumerate() {
        let r = |n: u32| zufall(i as u32 * 7 + n + 40_000);
        // 0 bei den Füßen, 1 am Scheitel.
        let hoch = (24.0 - w.mitte[1]) / 32.0;
        // `fern` ist 0 am Platz und 1 ganz draußen.
        let (fern, gross) = if zerfaellt {
            let p = ((t - 0.22 - (1.0 - hoch) * 0.46 - r(0) * 0.16) / 0.62).clamp(0.0, 1.0);
            (p * p, 1.0 - weich(p))
        } else {
            let p = ((t - 0.12 - hoch * 0.85 - r(0) * 0.22) / 0.62).clamp(0.0, 1.0);
            ((1.0 - p).powi(3), weich(p * 1.6))
        };
        if gross <= 0.01 {
            continue;
        }
        let m = if w.kopf { dreher.ort(w.mitte) } else { w.mitte };
        let winkel = m[2].atan2(m[0]) + fern * if zerfaellt { 0.9 } else { -2.2 };
        let weit = m[0].hypot(m[2]) + fern * (9.0 + 11.0 * r(1));
        // Beim Entstehen steigen die Würfel vom Boden auf, beim Zerfallen schweben sie davon.
        let y = m[1] + fern * if zerfaellt { -(6.0 + 12.0 * r(2)) } else { (23.0 - m[1]) * (0.35 + 0.5 * r(2)) };
        let ziel = if fern > 0.0 { [winkel.cos() * weit, y, winkel.sin() * weit] } else { m };
        let taumel = Lage::drehen(1, fern * (r(3) - 0.5) * 7.0).mal(Lage::drehen(0, fern * (r(4) - 0.5) * 7.0));
        for s in &w.seiten {
            aus(Seite {
                ecken: s.ecken.map(|p| {
                    let ab: P3 = std::array::from_fn(|i| (p[i] - w.mitte[i]) * gross);
                    let ab = if w.kopf { dreher.ort(ab) } else { ab };
                    let q = taumel.ort(ab);
                    [(ziel[0] + q[0]) * TEXEL, (24.0 - ziel[1] - q[1]) * TEXEL, -(ziel[2] + q[2]) * TEXEL]
                }),
                skin: s.skin,
            });
        }
    }
}

/// Wo die Kamera steht: Winkel um die Figur (Grad, 0 ist hinter ihr), Abstand, Neigung (Grad) und
/// wie sehr sie schon im Kopf der Figur steckt (0 bis 1).
pub fn kamera(t: f32, verlaesst: bool) -> (f32, f32, f32, f32) {
    if verlaesst {
        let a = weich(t / 0.6);
        (165.0 * weich(t / 0.95), 3.3 * a, 10.0, 1.0 - a)
    } else {
        let innen = weich((t - 2.25) / 0.75);
        // Erst fast von vorne, damit man das Gesicht entstehen sieht, dann herum und in den Kopf.
        (215.0 - 45.0 * weich(t / 1.8) - 170.0 * weich((t - 1.5) / 1.3), (3.4 - 0.4 * weich(t / 2.0)) * (1.0 - innen), 12.0, innen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn am_ende_steht_er_richtig_da() {
        for schmal in [false, true] {
            let mut alle = Vec::new();
            seiten(schmal, AUFBAU, false, [0.0; 2], &mut |s| alle.push(s));
            let vorher = alle.len();
            let y = |f: fn(f32, f32) -> f32, a: f32| alle.iter().flat_map(|s| s.ecken).map(|p| p[1]).fold(a, f);
            assert!(y(f32::min, 9.0).abs() < 0.03 && (y(f32::max, 0.0) - 1.9).abs() < 0.05);
            assert!(alle.iter().all(|s| s.skin.iter().all(|v| (0.0..=64.0).contains(v))));
            // Das Gesicht (Skin 8..16 im Quadrat) schaut nach vorne, nach +z.
            assert!(alle.iter().filter(|s| s.skin == [8.0, 8.0, 10.0, 10.0]).all(|s| s.ecken.iter().all(|p| p[2] > 0.2)));
            // Zu Beginn des Zerfalls ist er noch ganz, am Ende ist nichts mehr da.
            let mut n = 0;
            seiten(schmal, 0.0, true, [0.0; 2], &mut |_| n += 1);
            assert_eq!(n, vorher);
            n = 0;
            seiten(schmal, 1.5, true, [0.0; 2], &mut |_| n += 1);
            assert_eq!(n, 0);
        }
    }

    #[test]
    fn die_kamera_beginnt_und_endet_im_kopf() {
        let (w, d, _, i) = kamera(crate::fahrt::WECHSEL, false);
        assert!(w.abs() < 0.1 && d < 0.02 && i > 0.99);
        assert!(kamera(0.0, true).1 < 0.01);
        assert!((0..400).all(|i| kamera(i as f32 * 0.01, false).1 <= 4.0 && kamera(i as f32 * 0.01, true).1 <= 4.0));
    }
}
