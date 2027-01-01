//! Die Orte unter dem Lager: der Sturz durch den Boden, die Eishalle mit den Servertoren und der
//! Schacht, durch den man fällt, während die Welt lädt. Alles in echtem 3D.
use crate::compat::*;
use crate::buehne::{self, Buehne, FLACH, Lampe, Licht, OHNE_SCHATTEN, PORTAL, Quad, Stoffart};
use crate::fahrt::{Reise, Server, Stand, knopf, kurz, lade, mittig, server};
use crate::figuren::{Blatt, Lage, beuge, sammle, sammle_spieler, stelle};
use crate::haltung::{self, AUFPRALL, Haltung, KLOPFEN, STEHT};
use crate::sprache::t as tr;
use crate::szene::*;
use crate::{konto, Seite, Ton, Zustand, argb, fahrt, gesicht, rgb};
use mod_api::{ClientHost, CursorShape, DrawContext, GuiDraw};
use std::time::Instant;

/// Eine Textzeile mit Farben und Bildern. Als Makro, weil Horizons Prüfung für spätere Updates
/// `GuiDraw::Text { .. }` sonst mit dem Typ `Text` verwechselt und die Mod für unpassend hält.
macro_rules! schriftzug {
    ($art:ident, $text:expr, $x:expr, $y:expr, $farbe:expr) => {
        GuiDraw::$art { text: $text, x: $x, y: $y, color: $farbe, shadow: true }
    };
}

const EIS: &str = "minecraft:block/packed_ice";
const BLAUEIS: &str = "minecraft:block/blue_ice";
const SCHNEE: &str = "minecraft:block/snow";
const STEIN: &str = "minecraft:block/deepslate";
const RAHMEN: &str = "minecraft:block/polished_deepslate";
const AMETHYST: &str = "minecraft:block/amethyst_block";

impl Zustand {
    /// Stellt den Spieler auf die Bühne.
    pub fn stelle_spieler(&mut self, ort: P3, dreh: f32, haltung: Haltung, mass: f32, miene: gesicht::Miene) {
        self.hole_skin();
        self.lade_modelle_nur_spieler();
        let skin = self.skin.0.clone();
        let schmal = self.skin.1;
        let maske = self.maske.clone();
        let Some(k) = buehne::mit(|b| b.k) else { return };
        let Some(m) = self.modelle.as_mut().and_then(|m| m[0].as_mut()) else { return };
        let lage = haltung.stelle(m, ort, dreh, mass);
        let mut blaetter: Vec<Blatt> = Vec::new();
        let (kopf, rumpf) = sammle_spieler(m, schmal, lage, 0, &mut blaetter);
        let mut bilder = vec![(skin.clone(), [0.75, 0.7, 0.7])];
        let zeit = self.takt.elapsed().as_secs_f32();
        crate::figuren::ziehe_cape_an(rumpf.as_ref(), zeit, 0.12, &mut bilder, &mut blaetter);
        stelle(&blaetter, &bilder);
        if let Some(l) = &kopf {
            gesicht::zeichne(&k, l, &skin, &maske, &miene);
        }
    }

    /// Das Eisbärjunge, stehend oder zappelnd im Fall.
    pub fn stelle_baer(&mut self, zeit: f32, ort: P3, dreh: f32, kipp: P3, faellt: bool, mass: f32) {
        let Some(m) = self.modelle.as_mut().and_then(|m| m[2].as_mut()) else { return };
        let z = |phase: f32| if faellt { (zeit * 13.0 + phase).sin() * 0.7 } else { 0.0 };
        beuge(m, "head", if faellt { -0.2 } else { -0.15 }, (zeit * 0.7).sin() * 0.35, (zeit * 1.1).sin() * 0.06);
        for (n, p) in [("right_front_leg", 0.0), ("left_front_leg", 2.0), ("right_hind_leg", 3.4), ("left_hind_leg", 5.1)] {
            beuge(m, n, z(p), 0.0, 0.0);
        }
        let lage = Lage::figur(ort, dreh, 0.0, mass)
            .mal(Lage::schieben(0.0, 14.0, 0.0))
            .mal(Lage::drehen(0, kipp[0]))
            .mal(Lage::drehen(2, kipp[2]))
            .mal(Lage::schieben(0.0, -14.0, 0.0));
        let mut blaetter: Vec<Blatt> = Vec::new();
        sammle(m, "", lage, 0, &mut blaetter, &mut |_, _| {});
        let bilder = [("minecraft:entity/bear/polarbear_baby".to_owned(), [0.93, 0.93, 0.9])];
        stelle(&blaetter, &bilder);
    }
}

// ---- Der Sturz durch den Lagerboden ----

/// Welche Bodenfelder unter dem Spieler wegbrechen, und wann (Anteil am Flug).
pub fn loch(x: i32, z: i32) -> Option<f32> {
    let (dx, dz) = (x as f32 + 0.5 - SPIELER[0], z as f32 + 0.5 - SPIELER[2] + 0.2);
    let d = (dx * dx + dz * dz).sqrt();
    (d < 2.35).then(|| 0.24 + d * 0.050 + zufall((x * 31 + z * 57 + 900) as u32) * 0.02)
}
/// Das Beben läuft von der Mitte nach außen.
fn d_welle(x: i32, z: i32) -> f32 {
    -(x as f32 + 0.5 - SPIELER[0]).hypot(z as f32 + 0.5 - SPIELER[2]) * 2.2
}
/// Um wie viel etwas gefallen ist, das bei `ab` losfällt; `t` ist der Anteil am Flug.
pub fn fall(t: f32, ab: f32) -> f32 {
    let s = ((t - ab) * crate::FLUG).max(0.0);
    4.6 * s * s
}

/// Die Brocken, die Wände des Lochs und der Schacht darunter.
pub fn einsturz(b: &mut Buehne, t: f32) {
    let r = |n: i32| zufall((n + 40_000) as u32);
    for x in -1..6 {
        for z in -4..4 {
            let Some(ab) = loch(x, z) else {
                continue;
            };
            let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
            for (y, bild) in [(0, SCHNEE), (1, "minecraft:block/dirt"), (2, "minecraft:block/stone"), (3, STEIN)] {
                let n = (x * 97 + z * 131 + y * 17) * 5;
                let ab = ab + y as f32 * 0.02;
                let s = ((t - ab) * crate::FLUG).max(0.0);
                // Kurz bevor es fällt, zittert das Stück.
                let zittert = if t > 0.12 && t < ab { (t * 160.0 + d_welle(x, z)).sin() * 0.018 } else { 0.0 };
                let teile = 1;
                for i in 0..teile * teile * teile {
                    let g = 0.5 / teile as f32;
                    let q = |a: i32| if teile == 1 { 0.0 } else { (a as f32 - 0.5) * 0.5 };
                    let (a, c, d) = (q(i & 1), q(i >> 1 & 1), q(i >> 2 & 1));
                    let m = n + i * 3;
                    let weg = s * 0.3;
                    let mitte = [
                        fx + a + (r(m) - 0.5) * weg,
                        -0.5 - y as f32 + c - 4.6 * s * s * (0.85 + r(m + 1) * 0.3) + s * (0.5 + r(m + 2)) + zittert,
                        fz + d + (r(m + 2) - 0.5) * weg,
                    ];
                    b.quader(mitte, [g * 0.995; 3], [s * 1.8 * (r(m) - 0.5), s * 1.2 * (r(m + 1) - 0.5), s * 1.8 * (r(m + 2) - 0.5)], [bild; 3], [1.0; 3], None);
                }
            }
            // Wo ein Nachbar stehen bleibt, sieht man die Wand des Schachts.
            for (nx, nz, w) in [(1, 0, 0), (-1, 0, 1), (0, 1, 2), (0, -1, 3)] {
                if loch(x + nx, z + nz).is_some() {
                    continue;
                }
                for y in 0..18 {
                    let bild = match y {
                        0 => "minecraft:block/grass_block_snow",
                        1 | 2 => "minecraft:block/dirt",
                        _ if y < 9 => ["minecraft:block/stone", "minecraft:block/stone", "minecraft:block/coal_ore", "minecraft:block/iron_ore"][(r(x * 7 + z * 13 + y * 29 + w * 3) * 4.0) as usize % 4],
                        _ => [STEIN, STEIN, "minecraft:block/deepslate_diamond_ore", AMETHYST][(r(x * 11 + z * 17 + y * 31 + w * 5) * 4.0) as usize % 4],
                    };
                    let (x0, x1, z0, z1) = (x as f32, x as f32 + 1.0, z as f32, z as f32 + 1.0);
                    let (a, c) = match w {
                        0 => ([x1, z0], [x1, z1]),
                        1 => ([x0, z1], [x0, z0]),
                        2 => ([x1, z1], [x0, z1]),
                        _ => ([x0, z0], [x1, z0]),
                    };
                    let (o, u) = (-(y as f32), -(y as f32) - 1.0);
                    let bildnr = b.bild(bild);
                    b.fest.push(Quad {
                        p: [[a[0], o, a[1]], [c[0], o, c[1]], [c[0], u, c[1]], [a[0], u, a[1]]],
                        n: [-nx as f32, 0.0, -nz as f32],
                        uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        bild: bildnr,
                        farbe: [1.0; 3],
                        alpha: 1.0,
                        stoff: buehne::stoffart(bild, false),
                    });
                }
            }
        }
    }
}

// ---- Die Eishalle mit den Toren ----

/// Was man in der Halle treffen kann.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ziel {
    Tor(usize),
    Beitreten,
    Schritt(i32),
    Zurueck,
    Neu,
    Liste,
    /// Automatisch neu verbinden, an oder aus.
    Wieder,
}
/// So lange fällt man, bevor das Spiel verbindet.
pub const ABSPRUNG: f32 = 1.35;
/// Hier steht der Spieler in der Halle.
const STAND: P3 = [-2.75, 0.0, -1.1];

/// Eine Farbe je Server: die kräftigste aus seinem Bild, sonst eine aus dem Namen.
fn torfarbe(s: &Server) -> P3 {
    let mut am = (0.0, [0.45, 0.75, 1.0]);
    if let Some(bild) = &s.bild {
        let mut summe = [0.0f32; 3];
        let mut g = 0.0;
        for &(a, b, _, f) in bild.iter() {
            let c = rgb(f & 0xFF_FFFF);
            let satt = c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min);
            let w = (satt * satt + 0.002) * f32::from(b - a);
            summe = std::array::from_fn(|i| summe[i] + c[i] * w);
            g += w;
        }
        am = (g, summe.map(|v| v / g.max(1e-6)));
    }
    if am.0 <= 0.0 {
        let n = s.name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
        am.1 = rgb([0x5AB8FF, 0x9F7BFF, 0x5CF0C0, 0xFF9A5A, 0xFF6F9F][n as usize % 5]);
    }
    let hoch = am.1.iter().copied().fold(0.05, f32::max);
    am.1.map(|v| (v / hoch).clamp(0.12, 1.0))
}

/// Boden, Wände und Decke der Halle; in der Decke ist das Loch, durch das man kam.
fn halle(b: &mut Buehne, zeit: f32, bricht: Option<f32>) {
    let hoch = |x: i32, z: i32| zufall2(x + 300, z + 300);
    let platte = |b: &mut Buehne, p: [P3; 4], n: P3, bild: &str, farbe: P3| {
        let nr = b.bild(bild);
        b.fest.push(Quad { p, n, uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], bild: nr, farbe, alpha: 1.0, stoff: buehne::stoffart(bild, false) });
    };
    for x in -11..11i32 {
        for z in -12..13i32 {
            let (fx, fz) = (x as f32, z as f32);
            let (dx, dz) = (fx + 0.5 - STAND[0], fz + 0.5 - STAND[2]);
            let d = (dx * dx + dz * dz).sqrt();
            // Ein heller Kreis markiert, wo man steht.
            let bild = if d < 1.6 { BLAUEIS } else { EIS };
            let ab = d * 0.05 + hoch(x, z) * 0.05;
            if let Some(t) = bricht
                && d < 1.9
            {
                let s = ((t - 0.10 - ab) * ABSPRUNG).max(0.0);
                let r = |n: i32| zufall((x * 53 + z * 91 + n + 7000) as u32);
                b.quader(
                    [fx + 0.5 + (r(0) - 0.5) * s, -0.5 - 4.6 * s * s, fz + 0.5 + (r(1) - 0.5) * s],
                    [0.498; 3],
                    [s * 3.0 * (r(2) - 0.5), s * 2.0 * (r(3) - 0.5), s * 3.0 * (r(4) - 0.5)],
                    [bild; 3],
                    [0.9, 0.97, 1.05],
                    None,
                );
                // Unter dem Eis geht es tief hinab.
                for (nx, nz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let (ex, ez) = (dx + nx as f32, dz + nz as f32);
                    if (ex * ex + ez * ez).sqrt() < 1.9 {
                        continue;
                    }
                    let (cx, cz) = (fx + 0.5 + nx as f32 * 0.5, fz + 0.5 + nz as f32 * 0.5);
                    let (sx, sz) = (nz as f32 * 0.5, nx as f32 * 0.5);
                    for y in 0..16 {
                        let (o, u) = (-(y as f32), -(y as f32) - 1.0);
                        let q = r(20 + y * 3 + nx + nz * 7);
                        let bild = if y < 2 { BLAUEIS } else if q > 0.78 { AMETHYST } else if q > 0.5 && y < 7 { EIS } else { STEIN };
                        platte(b, [[cx - sx, o, cz - sz], [cx + sx, o, cz + sz], [cx + sx, u, cz + sz], [cx - sx, u, cz - sz]], [-nx as f32, 0.0, -nz as f32], bild, [0.9, 0.95, 1.0]);
                    }
                }
                continue;
            }
            platte(b, [[fx, 0.0, fz + 1.0], [fx + 1.0, 0.0, fz + 1.0], [fx + 1.0, 0.0, fz], [fx, 0.0, fz]], [0.0, 1.0, 0.0], bild, [0.80, 0.90, 1.0]);
            // Decke in Stufen, über dem Spieler offen.
            if d > 1.75 {
                let y = 6.6 + (hoch(x * 3, z * 5) * 2.2).floor() * 0.5 - ((fx.abs() - 5.0).max(0.0) * 0.5).floor() * 0.5;
                platte(b, [[fx, y, fz], [fx + 1.0, y, fz], [fx + 1.0, y, fz + 1.0], [fx, y, fz + 1.0]], [0.0, -1.0, 0.0], if hoch(x, z * 3) > 0.7 { SCHNEE } else { STEIN }, [0.8; 3]);
                if hoch(x * 7, z * 3) > 0.80 {
                    // Eiszapfen.
                    let l = 0.35 + hoch(x, z * 9) * 0.9;
                    b.quader([fx + 0.5, y - l / 2.0, fz + 0.5], [0.12, l / 2.0, 0.12], [0.0, 0.6, 0.0], [EIS; 3], [0.9, 1.0, 1.1], None);
                    b.quader([fx + 0.5, y - l - 0.18, fz + 0.5], [0.06, 0.2, 0.06], [0.0, 0.6, 0.0], [EIS; 3], [0.9, 1.0, 1.1], None);
                }
            }
        }
    }
    // Der Schacht nach oben: nur die Wände, das Mondlicht fällt hindurch.
    for i in 0..14 {
        let w = i as f32 / 14.0 * std::f32::consts::TAU;
        for y in 0..7 {
            b.quader([STAND[0] + w.cos() * 2.35, 7.2 + y as f32, STAND[2] + w.sin() * 2.35], [0.56, 0.5, 0.56], [0.0, -w, 0.0], [if y > 4 { SCHNEE } else { STEIN }; 3], [0.9; 3], None);
        }
    }
    // Wände: rundherum, nach oben enger, mit Eis und Kristallen darin.
    for i in 0..58i32 {
        let w = i as f32 / 58.0 * std::f32::consts::TAU;
        // Hinter der Kamera bleibt die Wand offen, sonst steckt sie darin.
        if w.sin() < -0.80 {
            continue;
        }
        for y in 0..8i32 {
            let z = zufall2(i * 5, y * 7 + 11);
            let r = 10.2 + z * 0.9 - (y as f32 - 3.0).max(0.0) * 0.45;
            let bild = if z > 0.90 { AMETHYST } else if z > 0.60 { EIS } else if y == 0 || z > 0.45 { SCHNEE } else { STEIN };
            b.quader([w.cos() * r * 1.02, 0.5 + y as f32, 2.4 + w.sin() * r], [0.62, 0.51, 0.62], [0.0, -w, 0.0], [bild; 3], [0.9; 3], None);
        }
    }
    // Kristallgruppen am Rand.
    let glueht = Stoffart { glut: 0.55 + 0.12 * (zeit * 0.9).sin(), rau: 0.16, art: buehne::FEST, extra: 0.0 };
    for (n, (x, z)) in [(-7.6, 3.4), (7.4, 1.6), (-6.4, 8.8), (6.8, 8.4), (-7.4, -2.2), (0.2, 11.0)].into_iter().enumerate() {
        for i in 0..6u32 {
            let r = |k: u32| zufall(n as u32 * 40 + i * 6 + k + 5200);
            let l = 0.35 + r(0) * 0.75;
            b.quader(
                [x + (r(1) - 0.5) * 1.3, l * 0.85, z + (r(2) - 0.5) * 1.1],
                [0.13 + r(3) * 0.07, l, 0.13 + r(3) * 0.07],
                [(r(4) - 0.5) * 0.9, r(5) * 3.0, (r(1) - 0.5) * 0.9],
                [AMETHYST; 3],
                [0.95, 0.85, 1.15],
                Some(glueht),
            );
        }
    }
}

/// Ein Tor mit dem Bild des Servers davor. `da` von 0 bis 1, `wach` für das gewählte.
#[allow(clippy::too_many_arguments)]
fn tor(b: &mut Buehne, zeit: f32, s: &Server, ort: P3, dreh: f32, mass: f32, wach: f32, da: f32) {
    let farbe = torfarbe(s);
    let aus = s.stand == Stand::Weg;
    let l = Lage::schieben(ort[0], ort[1] - (1.0 - da) * 3.6, ort[2]).mal(Lage::drehen(1, dreh)).mal(Lage::groesse(mass, mass, mass));
    let auf = |p: P3| l.ort(p);
    let kasten = |b: &mut Buehne, mitte: P3, halb: P3, bild: &str, stoff: Option<Stoffart>, ton: P3| b.quader(auf(mitte), halb.map(|v| v * mass), [0.0, dreh, 0.0], [bild; 3], ton, stoff);
    // Schlichter Rahmen mit leuchtender Kante.
    for x in [-1.22, 1.22] {
        kasten(b, [x, 1.55, 0.0], [0.17, 1.55, 0.22], RAHMEN, None, [1.0; 3]);
    }
    kasten(b, [0.0, 3.22, 0.0], [1.39, 0.17, 0.22], RAHMEN, None, [1.0; 3]);
    kasten(b, [0.0, 0.06, 0.0], [1.55, 0.06, 0.42], RAHMEN, None, [1.0; 3]);
    let leuchtet = Stoffart { glut: if aus { 0.0 } else { 0.9 + 1.5 * wach }, rau: 0.5, art: FLACH, extra: OHNE_SCHATTEN };
    for x in [-1.03, 1.03] {
        kasten(b, [x, 1.58, -0.02], [0.022, 1.46, 0.13], "", Some(leuchtet), farbe);
    }
    kasten(b, [0.0, 3.03, -0.02], [1.05, 0.022, 0.13], "", Some(leuchtet), farbe);
    let n = l.richtung([0.0, 0.0, -1.0]);
    if !aus {
        b.durch.push(Quad {
            p: [[-1.02, 3.02, 0.0], [1.02, 3.02, 0.0], [1.02, 0.12, 0.0], [-1.02, 0.12, 0.0]].map(auf),
            n,
            uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            bild: 0,
            farbe,
            alpha: da,
            stoff: Stoffart { glut: 0.75 + 0.8 * wach, rau: 1.0, art: PORTAL, extra: 0.0 },
        });
    }
    // Das Bild schwebt im Tor.
    let g = 0.66;
    let y = 1.62 + (zeit * 1.1 + ort[0]).sin() * 0.03;
    let glut = if aus { 0.03 } else { 0.24 + 0.10 * wach };
    let flach = |glut: f32| Stoffart { glut, rau: 0.7, art: FLACH, extra: OHNE_SCHATTEN };
    kasten(b, [0.0, y, -0.20], [g + 0.05, g + 0.05, 0.035], RAHMEN, None, [0.7; 3]);
    match &s.bild {
        Some(bild) => {
            for &(x0, x1, z, f) in bild.iter() {
                let q = |x: u8, z: u8| auf([(f32::from(x) / 16.0 - 1.0) * g, y - (f32::from(z) / 16.0 - 1.0) * g, -0.242]);
                b.fest.push(Quad {
                    p: [q(x0, z), q(x1, z), q(x1, z + 1), q(x0, z + 1)],
                    n,
                    uv: [[0.0; 2]; 4],
                    bild: 0,
                    farbe: rgb(f & 0xFF_FFFF).map(|v| if aus { v * 0.35 } else { v }),
                    alpha: 0.0,
                    stoff: flach(glut),
                });
            }
        }
        None => {
            // Ohne Bild: ein schlichter Stern in der Farbe des Tors.
            for (zeile, m) in ["...#...", "...#...", "..###..", "#######", "..###..", "...#...", "...#..."].iter().enumerate() {
                for (spalte, _) in m.char_indices().filter(|c| c.1 == '#') {
                    let q = |x: usize, z: usize| auf([(x as f32 / 3.5 - 1.0) * g * 0.8, y - (z as f32 / 3.5 - 1.0) * g * 0.8, -0.242]);
                    b.fest.push(Quad {
                        p: [q(spalte, zeile), q(spalte + 1, zeile), q(spalte + 1, zeile + 1), q(spalte, zeile + 1)],
                        n,
                        uv: [[0.0; 2]; 4],
                        bild: 0,
                        farbe,
                        alpha: 0.0,
                        stoff: flach(glut * 1.6),
                    });
                }
            }
        }
    }
}

impl Zustand {
    /// Die Beschreibung des gewählten Servers, wie in der Liste des Spiels: zwei Zeilen, 271 breit,
    /// mit Farben, Bildern und Köpfen.
    pub fn zeichne_motd(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, jetzt: Instant) {
        const BREIT: i32 = 271;
        let seit = jetzt.saturating_duration_since(self.seite_seit).as_secs_f32();
        let da = weich((seit - 0.55) / 0.6);
        if da < 0.05 || self.ziel.is_some() {
            return;
        }
        let alle = server();
        let Some(Server { stand: Stand::Da { motd, json, .. }, .. }) = alle.get(self.wahl) else { return };
        if self.motd.as_ref().is_none_or(|m| m.0 != *json) {
            // Kann das Spiel die Beschreibung nicht lesen, bleibt der reine Text mit seinen Farbcodes.
            let text = host.text_from_json(json).ok().flatten().or_else(|| host.text_from_legacy(motd).ok());
            let mut zeilen = text.and_then(|t| host.text_split(&t, BREIT).ok()).unwrap_or_default();
            zeilen.truncate(2);
            self.motd = Some((json.clone(), zeilen));
        }
        let Some((_, zeilen)) = &self.motd else { return };
        if !zeilen.iter().any(|z| host.text_width(z).is_ok_and(|b| b > 0)) {
            return;
        }
        let x = (draw.size()[0] as i32 - BREIT) / 2;
        // Auf schmalen Fenstern stehen die Wörter der Halle oben.
        let oben = if draw.size()[0] < 560.0 { 38 } else { 10 };
        let farbe = argb(rgb(0xA8A8A8), da);
        let alle: Vec<GuiDraw> = zeilen
            .iter()
            .enumerate()
            .map(|(i, z)| schriftzug!(Text, z.clone(), x, oben + 9 * i as i32, farbe))
            .collect();
        let _ = draw.gui_paint(&alle);
    }

    pub fn zeichne_server(&mut self, draw: &mut dyn DrawContext, maus: [f32; 2], jetzt: Instant) {
        let gr @ [w, h] = draw.size();
        self.groesse = gr;
        // Kam der Beitritt nicht zustande oder war eine andere Seite offen, geht es von vorne los.
        let vorher = self.zuletzt.map_or(0.0, |v| jetzt.saturating_duration_since(v).as_secs_f32());
        let haengt = self.ziel.is_some_and(|z| jetzt.saturating_duration_since(z.1).as_secs_f32() > ABSPRUNG + 4.0);
        if self.ziel.is_some() && (vorher > 0.4 || haengt) {
            self.gehe(Seite::Himmel, jetzt);
        }
        self.zuletzt = Some(jetzt);
        let zeit = self.zeit(jetzt);
        let seit = jetzt.saturating_duration_since(self.seite_seit).as_secs_f32();
        let da = weich((seit - 0.55) / 0.6);
        let alle = server();
        self.wahl = self.wahl.min(alle.len().saturating_sub(1));
        // Die Tore gleiten zur Wahl hin.
        let rest = self.wahl as f32 - self.gleitet;
        self.gleitet += rest * (vorher.min(0.1) * 9.0).min(1.0);
        let sturz = self.ziel.map(|z| (jetzt.saturating_duration_since(z.1).as_secs_f32() / ABSPRUNG).min(1.0));

        // Die Kamera steht still; nur der Kopf des Spielers folgt dem Zeiger.
        let rel = [0.0f32; 2];
        let eng = (1.7 - w / h).max(0.0) * 4.0;
        let mut k = Kamera {
            ort: [rel[0] * 0.45, 2.05 - rel[1] * 0.18, -7.0 - eng],
            yaw: -rel[0] * 1.9,
            pitch: 3.5 + rel[1] * 0.8,
            brennweite: h * 1.16,
            mitte: [w / 2.0, h * 0.47],
        };
        // Beim Ankommen folgt der Blick dem Spieler herunter, beim Absprung ihm hinterher.
        let an = weich(seit / 1.0);
        k = Kamera { ort: [k.ort[0] - 1.2, k.ort[1] + 2.4, k.ort[2] + 1.0], pitch: -16.0, yaw: -14.0, ..k }.misch(k, an);
        // Den Aufprall und das Aufstehen sieht man aus der Nähe, dann fährt die Kamera zurück.
        let nah = weich((seit - 0.30) / 0.65) * (1.0 - weich((seit - 2.7) / 1.5));
        k = k.misch(Kamera { ort: [STAND[0] + 0.75, 1.75, -5.4 - eng * 0.5], yaw: 7.0, pitch: 11.0, ..k }, nah);
        if let Some(t) = sturz {
            let e = weich((t - 0.15) / 0.85);
            k = k.misch(Kamera { ort: [STAND[0], 4.4 - 2.4 * e * e, STAND[2] - 1.1], yaw: 0.0, pitch: 80.0, ..k }, weich((t - 0.10) / 0.55));
        }
        // Der Aufprall ist zu spüren.
        let nach = seit - AUFPRALL;
        if (0.0..0.6).contains(&nach) {
            k.ort[1] += 0.07 * (-8.0 * nach).exp() * (nach * 55.0).cos();
        }
        buehne::oeffne(k);
        let mut lampen = Vec::new();
        self.treffer.clear();
        buehne::mit(|b| {
            halle(b, zeit, sturz);
            for (i, s) in alle.iter().enumerate() {
                let d = i as f32 - self.gleitet;
                if d.abs() > 3.6 {
                    continue;
                }
                let wach = 1.0 - weich(d.abs() * 1.4);
                let ort = [d * 3.35 + 0.35 * d.signum() * weich(d.abs()), 0.0, 3.1 + 1.15 * d.abs().powf(1.35)];
                let (dreh, mass) = (d * 0.27, 1.0 + 0.10 * wach);
                let sichtbar = da * (1.0 - weich((d.abs() - 2.9) / 0.7));
                if sichtbar < 0.01 {
                    continue;
                }
                tor(b, zeit, s, ort, dreh, mass, wach, sichtbar);
                if s.stand != Stand::Weg {
                    lampen.push(Lampe { ort: [ort[0] - d * 0.1, 1.6, ort[2] - 0.9], weite: 7.5, farbe: torfarbe(s).map(|v| v * (1.1 + 2.0 * wach) * sichtbar) });
                }
                // Der Umriss im Bild zum Anklicken.
                let ecken = [[-1.4, 0.0, 0.0], [1.4, 0.0, 0.0], [-1.4, 3.4, 0.0], [1.4, 3.4, 0.0]]
                    .map(|p| k.bild([ort[0] + p[0] * dreh.cos() * mass, p[1] * mass, ort[2] - p[0] * dreh.sin() * mass]));
                if let [Some(a), Some(b2), Some(c), Some(e)] = ecken {
                    let xs = [a.0[0], b2.0[0], c.0[0], e.0[0]];
                    let ys = [a.0[1], b2.0[1], c.0[1], e.0[1]];
                    let (x0, x1) = (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
                    let (y0, y1) = (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max));
                    self.treffer.push(([x0, y0, x1 - x0, y1 - y0], Ziel::Tor(i)));
                }
            }
            // Staub und feiner Schnee im Lichtstrahl.
            for i in 0..90u32 {
                let r = |n: u32| zufall(i * 5 + n + 6100);
                let y = 8.0 - (r(0) * 8.0 + zeit * (0.12 + r(1) * 0.22)).rem_euclid(8.0);
                let (a, d) = (r(2) * std::f32::consts::TAU + zeit * 0.1, r(3).sqrt() * 1.7);
                b.klotz([STAND[0] + a.cos() * d, y, STAND[2] + a.sin() * d], 0.022, [0.85, 0.93, 1.0], 0.8, 1.6);
            }
        });
        // Der Aufprall wirbelt Schnee und Eissplitter auf; beim Abklopfen rieselt es von ihm herab.
        buehne::mit(|b| {
            let s = seit - AUFPRALL;
            if (0.0..1.6).contains(&s) {
                for i in 0..70u32 {
                    let r = |n: u32| zufall(i * 7 + n + 7300);
                    let (w, v) = (r(0) * std::f32::consts::TAU, 0.7 + 2.4 * r(1));
                    let weg = v * (1.0 - (-2.2 * s).exp()) / 2.2 + 0.25;
                    let y = (0.06 + (0.8 + 2.4 * r(2)) * s - 4.6 * s * s).max(0.03);
                    let blass = 1.0 - weich((s - 0.5 - 0.6 * r(3)) / 0.45);
                    let farbe = if i % 3 == 0 { [0.62, 0.82, 1.0] } else { [0.93, 0.97, 1.0] };
                    b.klotz([STAND[0] + w.cos() * weg, y, STAND[2] + w.sin() * weg], 0.03 + 0.035 * r(4), farbe, blass, 0.9);
                }
                // Ein Schneering läuft über den Boden.
                for i in 0..40u32 {
                    let w = i as f32 / 40.0 * std::f32::consts::TAU + zufall(i + 7900) * 0.1;
                    let weg = 0.4 + 1.7 * (1.0 - (-3.0 * s).exp());
                    b.klotz([STAND[0] + w.cos() * weg, 0.07, STAND[2] + w.sin() * weg], 0.06, [0.9, 0.95, 1.0], 0.55 * (1.0 - weich(s / 0.7)), 0.7);
                }
            }
            for i in 0..34u32 {
                let r = |n: u32| zufall(i * 6 + n + 8100);
                let s = seit - KLOPFEN - 0.05 - r(0) * 1.35;
                if (0.0..0.9).contains(&s) {
                    let (w, v) = (r(1) * std::f32::consts::TAU, 0.25 + 0.5 * r(2));
                    // Zuletzt fällt es vom Kopf.
                    let oben = if r(0) > 0.7 { 1.75 } else { 0.85 + 0.5 * r(3) };
                    let y = (oben + 0.3 * s - 4.6 * s * s).max(0.03);
                    b.klotz([STAND[0] + w.cos() * (0.24 + v * s), y, STAND[2] - 0.05 + w.sin() * (0.24 + v * s)], 0.022 + 0.02 * r(4), [0.80, 0.92, 1.0], 1.0 - weich((s - 0.6) / 0.3), 1.0);
                }
            }
        });
        // Spieler und Eisbärjunges kommen durch das Loch in der Decke.
        let landet = ((seit - 0.05) / (AUFPRALL - 0.05)).clamp(0.0, 1.0);
        let hoehe = 7.0 * (1.0 - landet.powf(1.4));
        let tief = sturz.map_or(0.0, |t| 4.6 * ((t - 0.13) * ABSPRUNG).max(0.0).powi(2));
        let kopf = k.bild([STAND[0], 1.6, STAND[2]]).map_or([w * 0.25, h * 0.4], |p| p.0);
        // Er liegt quer im Bild und dreht sich beim Aufstehen zum Betrachter.
        let dreh = -0.50 - 1.55 * (1.0 - weich((seit - AUFPRALL - 1.0) / 1.1));
        let blick = (-((maus[0] - kopf[0]) / (h * 0.7)).atan() - dreh).clamp(-0.9, 0.9);
        let nick = ((maus[1] - kopf[1]) / (h * 0.9)).atan().clamp(-0.4, 0.5);
        let faellt = seit < AUFPRALL || tief > 0.0;
        let schau = [(maus[0] - kopf[0]) / (h * 0.5), (maus[1] - kopf[1]) / (h * 0.5)].map(|v| v.clamp(-1.0, 1.0));
        let mut miene = gesicht::leerlauf(zeit, schau);
        miene = miene.misch(miene.erschrickt(), gesicht::gefuehl(seit, AUFPRALL - 0.1, 0.75));
        miene = miene.misch(miene.grummelt(), gesicht::gefuehl(seit, AUFPRALL + 1.1, 1.0));
        miene = miene.misch(miene.lacht(), gesicht::gefuehl(seit, STEHT - 0.15, 0.7));
        if faellt {
            miene = miene.staunt();
        }
        let mut haltung = haltung::landung(seit, zeit, blick, nick);
        if let Some(t) = sturz {
            haltung = haltung.misch(haltung::faellt(zeit), weich((t - 0.14) / 0.25));
        }
        self.stelle_spieler([STAND[0], hoehe - tief, STAND[2]], dreh, haltung, 0.9375, miene);
        let kipp = if faellt { [zeit * 2.0, 0.0, 0.6] } else { [0.0; 3] };
        let spaeter = 9.0 * (1.0 - ((seit - 0.62) / 0.75).clamp(0.0, 1.0).powi(2));
        self.stelle_baer(zeit, [STAND[0] + 1.25, spaeter - tief * 0.9, STAND[2] + 0.55], 0.45, kipp, faellt || spaeter > 0.0, 0.95);

        let mut l = Licht::nacht(zeit);
        l.himmel = 1.0;
        // Mondlicht fällt schräg durch das Loch in der Decke.
        l.mond = ([0.10, 1.0, -0.13], 0.05, [0.62, 0.80, 1.15].map(|v| v * 5.2), [0.0, 3.0, 2.0], 13.0);
        l.ambient = [0.075, 0.115, 0.20];
        l.nebel = ([0.030, 0.052, 0.105], 0.045);
        l.strahlen = 1.7;
        l.belichtung = 1.2;
        l.bloom = 0.5;
        for (x, z) in [(-7.0, 3.2), (6.8, 1.6), (6.4, 7.6), (-6.0, 8.0)] {
            lampen.push(Lampe { ort: [x, 1.1, z], weite: 5.5, farbe: [0.62, 0.30, 1.0].map(|v| v * 1.1) });
        }
        // Ein sanftes Licht von vorn, damit man das Gesicht sieht.
        lampen.push(Lampe { ort: [STAND[0] + 0.9, 2.3, STAND[2] - 2.6], weite: 5.0, farbe: [0.80, 0.90, 1.1].map(|v| v * 1.5) });
        if let Some(t) = sturz {
            lampen.push(Lampe { ort: [STAND[0], -5.0, STAND[2]], weite: 9.0, farbe: [0.45, 0.65, 1.3].map(|v| v * 7.0 * t) });
        }
        l.lampen = lampen;
        buehne::schliesse(draw, l);

        if sturz.is_none() {
            self.halle_schrift(draw, gr, maus, zeit, da, &alle);
        }
        let blende = sturz.map_or(1.0 - weich(seit / 0.35), |t| weich((t - 0.80) / 0.20));
        if blende > 0.0 {
            draw.fill([0.0, 0.0, w, h], argb([0.02, 0.03, 0.06], blende));
        }
    }

    /// Schrift und Knöpfe: nur das Nötigste, unten in der Mitte.
    fn halle_schrift(&mut self, draw: &mut dyn DrawContext, [w, h]: [f32; 2], maus: [f32; 2], zeit: f32, da: f32, alle: &[Server]) {
        if da < 0.02 {
            return;
        }
        draw.fill_gradient([0.0, h - 96.0, w, 96.0], argb([0.01, 0.015, 0.03], 0.0), argb([0.01, 0.015, 0.03], 0.82 * da));
        let mitte = (w / 2.0).round();
        let y = h - 66.0;
        let mut neu: Vec<([f32; 4], Ziel)> = Vec::new();
        if let Some(s) = alle.get(self.wahl) {
            let name = kurz(draw, &s.name, w * 0.26);
            let b = draw.text_width(&name) * 2.0;
            draw.text_scaled(&name, [(mitte - b / 2.0).round(), y], argb([1.0; 3], da), true, 2.0);
            let (t, f) = match &s.stand {
                Stand::Fragt => (["·", "· ·", "· · ·"][(zeit * 3.0) as usize % 3].to_owned(), rgb(0x9FB4D0)),
                Stand::Da { spieler: Some((n, max)), ms, .. } => (format!("{n} / {max} online   ·   {ms} ms"), rgb(0x9FE8C8)),
                Stand::Da { ms, .. } => (format!("online   ·   {ms} ms"), rgb(0x9FE8C8)),
                Stand::Weg => (tr("nicht erreichbar", "unreachable").to_owned(), rgb(0xF0968A)),
            };
            mittig(draw, &t, mitte, y + 20.0, argb(f, da));
            let r = [mitte - 60.0, h - 30.0, 120.0, 20.0];
            knopf(draw, r, tr("Beitreten", "Join"), drin(r, maus), da);
            neu.push((r, Ziel::Beitreten));
        } else {
            mittig(draw, tr("Noch keine Server in deiner Liste", "No servers in your list yet"), mitte, y + 8.0, argb([1.0; 3], da));
        }
        for (t, x, z) in [("<", mitte - 88.0, Ziel::Schritt(-1)), (">", mitte + 68.0, Ziel::Schritt(1))] {
            let geht = if z == Ziel::Schritt(-1) { self.wahl > 0 } else { self.wahl + 1 < alle.len() };
            if geht {
                let r = [x, h - 30.0, 20.0, 20.0];
                knopf(draw, r, t, drin(r, maus), da);
                neu.push((r, z));
            }
        }
        // Rechts unten nur Worte, keine Kästen.
        {
            let an = konto::an(konto::RECONNECT);
            let (t, z) = ("Auto-Reconnect: ", if an { tr("an", "on") } else { tr("aus", "off") });
            let (b, bz) = (draw.text_width(t), draw.text_width(z));
            let ty = if w < 560.0 { 20.0 } else { h - 40.0 };
            let x = w - 10.0 - b - bz;
            let r = [x - 4.0, ty - 4.0, b + bz + 8.0, 14.0];
            draw.text(t, [x, ty], argb(if drin(r, maus) { rgb(0xFFFFFF) } else { rgb(0xA9BAD2) }, da), true);
            draw.text(z, [x + b, ty], argb(if an { rgb(0x9FE8C8) } else { rgb(0xF0968A) }, da), true);
            if drin(r, maus) {
                draw.request_cursor(CursorShape::PointingHand);
            }
            draw.focus_target(r, ());
            neu.push((r, Ziel::Wieder));
        }
        let mut x = w - 10.0;
        for (t, z) in [(tr("Zurück", "Back"), Ziel::Zurueck), (tr("Liste bearbeiten", "Edit list"), Ziel::Liste), (tr("Neu laden", "Refresh"), Ziel::Neu)] {
            let b = draw.text_width(t);
            // Auf schmalen Fenstern rutschen sie nach oben, damit nichts übereinander liegt.
            let ty = if w < 560.0 { 6.0 } else { h - 24.0 };
            let r = [x - b - 4.0, ty - 4.0, b + 8.0, 16.0];
            let hell = drin(r, maus);
            draw.text(t, [x - b, ty], argb(if hell { rgb(0xFFFFFF) } else { rgb(0xA9BAD2) }, da), true);
            if hell {
                draw.fill([x - b, ty + 10.0, b, 1.0], argb([1.0; 3], da));
                draw.request_cursor(CursorShape::PointingHand);
            }
            draw.focus_target(r, ());
            neu.push((r, z));
            x -= b + 18.0;
        }
        neu.append(&mut self.treffer);
        // Das vorderste Tor gewinnt.
        let wahl = self.gleitet;
        neu.sort_by(|a, b| {
            let r = |z: &Ziel| if let Ziel::Tor(i) = z { 1.0 + (*i as f32 - wahl).abs() } else { 0.0 };
            r(&a.1).total_cmp(&r(&b.1))
        });
        if let Some((_, Ziel::Tor(_))) = neu.iter().find(|t| drin(t.0, maus)) {
            draw.request_cursor(CursorShape::PointingHand);
        }
        self.treffer = neu;
    }

    /// Ein Klick in der Halle; gibt zurück, ob das Spiel seine eigene Liste öffnen soll.
    pub fn klick_server(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) -> bool {
        if self.ziel.is_some() {
            return false;
        }
        let Some((_, ziel)) = self.treffer.iter().find(|t| drin(t.0, maus)).copied() else { return false };
        match ziel {
            Ziel::Tor(i) if i != self.wahl => {
                self.wahl = i;
                ton("minecraft:block.amethyst_block.chime", 0.5, 1.2, 0);
            }
            Ziel::Tor(_) | Ziel::Beitreten => self.springe(ton, jetzt),
            Ziel::Schritt(n) => self.blaettere(ton, n),
            Ziel::Zurueck => {
                ton("minecraft:ui.button.click", 0.25, 1.0, 0);
                self.steige_auf(ton, jetzt);
            }
            Ziel::Wieder => {
                ton("minecraft:ui.button.click", 0.25, 1.0, 0);
                konto::schalte(konto::RECONNECT);
            }
            Ziel::Neu => {
                ton("minecraft:ui.button.click", 0.25, 1.0, 0);
                lade();
            }
            Ziel::Liste => {
                ton("minecraft:ui.button.click", 0.25, 1.0, 0);
                self.gehe(Seite::Lager, jetzt);
                return true;
            }
        }
        false
    }
    /// Der Boden bricht, und es geht hinab zum gewählten Server.
    pub fn springe(&mut self, ton: Ton<'_>, jetzt: Instant) {
        let alle = server();
        let Some(s) = alle.get(self.wahl) else { return };
        if self.ziel.is_some() {
            return;
        }
        self.ziel = Some((self.wahl, jetzt));
        self.zielname = Some(s.name.clone());
        ton("minecraft:block.glass.break", 0.9, 0.6, 1);
        ton("minecraft:block.glass.break", 0.7, 0.8, 4);
        ton("minecraft:block.deepslate.break", 0.8, 0.7, 6);
    }
    pub fn blaettere(&mut self, ton: Ton<'_>, n: i32) {
        let zahl = server().len();
        let neu = (self.wahl as i32 + n).clamp(0, zahl.saturating_sub(1) as i32) as usize;
        if neu != self.wahl && self.ziel.is_none() {
            self.wahl = neu;
            ton("minecraft:block.amethyst_block.chime", 0.5, 1.0 + 0.1 * n as f32, 0);
        }
    }
    /// Die Adresse, sobald der Absprung vorbei ist.
    pub fn abflug(&self) -> Option<String> {
        let (i, seit) = self.ziel?;
        (seit.elapsed().as_secs_f32() >= ABSPRUNG).then(|| server().get(i).map(|s| s.adresse.clone()))?
    }
}

// ---- Der Schacht, während die Welt lädt ----

/// Die Schichten, durch die man fällt, von oben nach unten.
fn schicht(tief: f32, z: f32, y: f32) -> (&'static str, f32) {
    match tief {
        _ if tief < 0.18 => (if z > 0.55 { SCHNEE } else if z > 0.25 { EIS } else { BLAUEIS }, 0.0),
        _ if tief < 0.42 => {
            let erz = ["minecraft:block/coal_ore", "minecraft:block/iron_ore", "minecraft:block/gold_ore", "minecraft:block/lapis_ore", "minecraft:block/emerald_ore"];
            (if z > 0.90 { erz[(y * 97.0) as usize % 5] } else { "minecraft:block/stone" }, 0.0)
        }
        _ if tief < 0.68 => (if z > 0.92 { "minecraft:block/deepslate_diamond_ore" } else if z > 0.86 { "minecraft:block/deepslate_redstone_ore" } else if z > 0.80 { "minecraft:block/magma" } else { STEIN }, 0.0),
        _ => (if z > 0.91 { "minecraft:block/glowstone" } else if z > 0.32 { AMETHYST } else { "minecraft:block/smooth_basalt" }, 0.0),
    }
}

impl Zustand {
    pub fn zeichne_reise(&mut self, draw: &mut dyn DrawContext, r: &Reise<'_>, jetzt: Instant) -> bool {
        let laeuft = self.reise.is_some_and(|(_, zuletzt)| jetzt.saturating_duration_since(zuletzt).as_secs_f32() < fahrt::LANGE);
        if crate::wahl::aus() || !(r.neu || laeuft) {
            return false;
        }
        self.takte(jetzt);
        if !laeuft || self.ziel.is_some() {
            self.reise = Some((jetzt, jetzt));
            self.balken = 0.0;
            // Wer später zurückkommt, landet wieder im Lager.
            (self.seite, self.flug, self.angefragt) = (Seite::Lager, None, false);
            if self.ziel.is_none() {
                self.zielname = None;
            }
        }
        self.ziel = None;
        self.reise_im_bild = true;
        let dt = self.reise.map_or(0.0, |v| jetzt.saturating_duration_since(v.1).as_secs_f32()).min(0.1);
        let beginn = self.reise.map_or(jetzt, |v| v.0);
        self.reise = Some((beginn, jetzt));
        let zeit = jetzt.saturating_duration_since(beginn).as_secs_f32();
        let gr @ [w, h] = draw.size();
        let soll = match r.anteil {
            Some(a) => a.clamp(0.0, 1.0),
            None if r.beigetreten => 0.98 - 0.30 * (-zeit * 0.35).exp(),
            None => 0.60 * (1.0 - (-zeit * 0.7).exp()),
        };
        self.balken += (soll - self.balken).max(0.0) * (dt * 3.0).min(1.0);
        let weg = self.balken;

        // Die Kamera kreist langsam um den Fallenden und schaut schräg hinab.
        let a = 0.55 + zeit * 0.14;
        let weit = 3.05 + 0.15 * (zeit * 0.6).sin();
        let k = Kamera {
            ort: [-a.sin() * weit, 1.75 + 0.35 * (zeit * 0.45).sin(), -a.cos() * weit],
            yaw: a.to_degrees() - 8.0,
            pitch: 24.0 + 5.0 * (zeit * 0.45).sin(),
            brennweite: h * 0.86,
            mitte: [w / 2.0, h * 0.44],
        };
        buehne::oeffne(k);
        let tempo = 15.0;
        // Nichts darf der Kamera direkt vor die Linse geraten.
        let im_weg = |x: f32, z: f32, frei: f32| (x - k.ort[0]).hypot(z - k.ort[2]) < frei;
        let gefallen = zeit * tempo;
        buehne::mit(|b| {
            const SPALTEN: i32 = 22;
            let (oben, unten) = (7, -24);
            let ganz = gefallen.floor();
            let teil = gefallen - ganz;
            for zeile in unten..=oben {
                let nr = zeile - ganz as i32;
                let y = zeile as f32 + teil;
                // Welche Schicht, hängt vom Fortschritt ab; nach unten sieht man schon die nächste.
                let tief = (weg * 0.92 - zeile as f32 * 0.004).clamp(0.0, 1.0);
                for s in 0..SPALTEN {
                    let z = zufall2(nr * 3 + 9000, s * 7);
                    let z2 = zufall2(nr * 5 + 900, s * 11 + 3);
                    let w = (s as f32 + if nr.rem_euclid(2) == 0 { 0.0 } else { 0.5 }) / SPALTEN as f32 * std::f32::consts::TAU;
                    let radius = 4.4 + if z2 > 0.86 { 0.30 } else { 0.0 };
                    let (bild, _) = schicht(tief + (z2 - 0.5) * 0.025, z, z2);
                    b.quader([w.cos() * radius, y, w.sin() * radius], [0.64, 0.5, 0.64], [0.0, -w, 0.0], [bild; 3], [1.0; 3], None);
                }
            }
            // Brocken fallen mit, manche schneller, manche langsamer.
            for i in 0..11u32 {
                let r = |n: u32| zufall(i * 9 + n + 8800);
                let y = 8.0 - (r(0) * 20.0 + zeit * (0.8 + r(1) * 2.6) * if i % 2 == 0 { 1.0 } else { -1.0 }).rem_euclid(20.0);
                let (w, d) = (r(2) * std::f32::consts::TAU + zeit * 0.15, 1.35 + r(3) * 1.9);
                let g = 0.06 + r(4) * 0.10;
                if im_weg(w.cos() * d, w.sin() * d, 1.3) {
                    continue;
                }
                let bild = [SCHNEE, EIS, "minecraft:block/stone", AMETHYST][(r(5) * 1.6 + weg * 3.0) as usize % 4];
                b.quader([w.cos() * d, y, w.sin() * d], [g; 3], [zeit * (r(6) * 3.0 + 0.6), zeit * (r(7) * 2.0), 0.4], [bild; 3], [1.0; 3], None);
            }
            // Fahrtwind.
            for i in 0..46u32 {
                let r = |n: u32| zufall(i * 5 + n + 9900);
                let y = (r(0) * 26.0 + zeit * (tempo + r(1) * 9.0)).rem_euclid(26.0) - 18.0;
                let (w, d) = (r(2) * std::f32::consts::TAU, 2.0 + r(3) * 1.9);
                if im_weg(w.cos() * d, w.sin() * d, 0.8) {
                    continue;
                }
                b.tafel([w.cos() * d, y, w.sin() * d], 0.012, 0.5 + r(4) * 0.6, [0.80, 0.92, 1.0], 0.55, Stoffart { glut: 1.3, rau: 1.0, art: FLACH, extra: 0.0 });
            }
            b.schein([0.0, -20.0, 0.0], 9.0, [1.0, 0.80, 0.50], 0.8 + 1.4 * weg * weg);
        });
        let miene = {
            let m = gesicht::leerlauf(zeit, [(zeit * 0.7).sin() * 0.6, 0.6]);
            let t = zeit % 5.0;
            m.misch(m.staunt(), 1.0 - weich((zeit - 1.2) / 0.5)).misch(m.lacht(), gesicht::gefuehl(t, 1.8, 2.0))
        };
        let wippt = [(zeit * 0.8).sin() * 0.07, (zeit * 1.1).sin() * 0.07, (zeit * 0.7).cos() * 0.06];
        self.stelle_spieler([wippt[0], wippt[1] - 0.55, wippt[2]], a + 0.40 + 0.22 * (zeit * 0.4).sin(), Haltung { neig: -0.85 + 0.08 * (zeit * 1.1).sin(), ..haltung::faellt(zeit) }, 0.9375, miene);
        let (bx, bz) = ((-a + 0.35).cos() * 1.35, (-a + 0.35).sin() * 1.35);
        self.stelle_baer(zeit, [bx, 0.15 + (zeit * 1.4).sin() * 0.35, bz], a + 2.4 + 0.3 * (zeit * 0.5).sin(), [0.30 * (zeit * 0.9).sin(), 0.0, 0.22 * (zeit * 0.7).sin()], true, 0.95);

        let mut l = Licht::nacht(zeit);
        l.himmel = 2.0;
        l.tief = 0.25 + weg * weg;
        // Das Licht kommt von unten und wird mit jedem Meter heller; der Fallende wirft Schatten nach oben.
        l.feuer = ([wippt[0] * 0.5 + 0.5, -5.2, 0.4], 0.35, [1.0, 0.66, 0.34].map(|v| v * (24.0 + 14.0 * weg * weg)), 34.0);
        l.lampen = vec![
            Lampe { ort: [k.ort[0] * 0.75, 2.6, k.ort[2] * 0.75], weite: 9.0, farbe: [0.55, 0.75, 1.0].map(|v| v * 7.0) },
            Lampe { ort: [-k.ort[2] * 0.7, 0.6, k.ort[0] * 0.7], weite: 8.0, farbe: [0.70, 0.40, 1.0].map(|v| v * (1.0 + 4.0 * weg)) },
        ];
        l.ambient = [0.085, 0.105, 0.160];
        l.nebel = ([0.050 + 0.10 * weg, 0.050 + 0.06 * weg, 0.085], 0.055);
        l.strahlen = 1.6;
        l.bloom = 0.5;
        l.belichtung = 1.05;
        buehne::schliesse(draw, l);

        // Unten nur der Name und eine feine Linie.
        draw.fill_gradient([0.0, h - 70.0, w, 70.0], argb([0.01, 0.012, 0.025], 0.0), argb([0.01, 0.012, 0.025], 0.80));
        let titel = match (&self.zielname, r.server) {
            (Some(n), true) => n.clone(),
            (None, true) => tr("Verbinden", "Connecting").to_owned(),
            _ => tr("Deine Welt", "Your world").to_owned(),
        };
        let titel = kurz(draw, &titel, w * 0.3);
        let niedrig = h < 300.0;
        // Auf kleinen Fenstern sitzt der Abbrechen-Knopf unten, dann steht der Name oben.
        let y = if niedrig { 24.0 } else { h - 34.0 };
        let b = draw.text_width(&titel) * 1.5;
        draw.text_scaled(&titel, [((w - b) / 2.0).round(), y - 12.0], 0xFFFF_FFFF, true, 1.5);
        let lang = (w * 0.36).clamp(120.0, 300.0).round();
        let x = ((w - lang) / 2.0).round();
        draw.fill([x, y + 6.0, lang, 1.0], 0x60B0_C4E0);
        draw.fill([x, y + 6.0, (lang * weg).round(), 1.0], 0xFFFF_FFFF);
        draw.fill([x + (lang * weg).round() - 1.0, y + 5.0, 3.0, 3.0], 0xFFFF_FFFF);
        if !niedrig {
            mittig(draw, r.status, w / 2.0, y + 15.0, argb(rgb(0xA9BAD2), 0.95));
        }
        if let Some(q) = r.abbrechen {
            // Klein in der Mitte der Stelle, an der das Spiel den Klick erwartet.
            let klein = [q[0] + 62.0, q[1] + 2.0, q[2] - 124.0, q[3] - 4.0];
            knopf(draw, klein, tr("Abbrechen", "Cancel"), drin(klein, r.maus), weich((zeit - 2.5) / 0.6));
        }
        let dunkel = 1.0 - weich(zeit / 0.5);
        if dunkel > 0.0 {
            draw.fill([0.0, 0.0, gr[0], gr[1]], argb([0.02, 0.03, 0.06], dunkel));
        }
        true
    }
}
