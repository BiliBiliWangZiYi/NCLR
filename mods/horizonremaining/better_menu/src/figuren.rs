//! Figuren aus echten Modellen, in derselben Perspektive und im selben Licht wie die Szene.
//!
//! Die Tiermodelle kommen vom Spiel (`bake_layer`). Der Spieler wird hier selbst gebaut, damit er
//! Knie und Ellenbogen hat und am Feuer sitzen kann.
use crate::szene::{P3, laenge, minus, punkt};
use mod_api::{
    CubeDeformation, CubeListBuilder, LayerDefinition, MeshDefinition, ModelPart, PartPose,
};

/// Eine Bewegung im Raum: drei Zeilen Drehung und Größe, dazu die Verschiebung.
#[derive(Clone, Copy, Debug)]
pub struct Lage(pub [[f32; 4]; 3]);

impl Lage {
    pub fn schieben(x: f32, y: f32, z: f32) -> Self {
        Self([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]])
    }
    pub fn groesse(x: f32, y: f32, z: f32) -> Self {
        Self([[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0]])
    }
    /// Drehung um eine Achse (0 x, 1 y, 2 z) im Bogenmaß.
    pub fn drehen(achse: usize, w: f32) -> Self {
        let (s, c) = w.sin_cos();
        let mut m = Self::groesse(1.0, 1.0, 1.0);
        let (a, b) = ((achse + 1) % 3, (achse + 2) % 3);
        m.0[a][a] = c;
        m.0[a][b] = -s;
        m.0[b][a] = s;
        m.0[b][b] = c;
        m
    }
    pub fn mal(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                (0..3).map(|k| self.0[i][k] * b.0[k][j]).sum::<f32>() + if j == 3 { self.0[i][3] } else { 0.0 }
            })
        }))
    }
    pub fn ort(&self, p: P3) -> P3 {
        self.0.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }
    pub fn richtung(&self, n: P3) -> P3 {
        let v = self.0.map(|r| r[0] * n[0] + r[1] * n[1] + r[2] * n[2]);
        let l = laenge(v).max(1e-6);
        v.map(|c| c / l)
    }
    /// Eine Figur mit den Füßen bei `fuss`, um `dreh` nach links gewandt (Bogenmaß), `mass` Blöcke
    /// je 16 Texel. Modelle zählen y nach unten und schauen nach -z, also zum Betrachter.
    pub fn figur(fuss: P3, dreh: f32, neig: f32, mass: f32) -> Self {
        let s = mass / 16.0;
        Self::schieben(fuss[0], fuss[1], fuss[2])
            .mal(Self::drehen(1, dreh))
            .mal(Self::drehen(0, neig))
            .mal(Self::groesse(s, -s, s))
            .mal(Self::schieben(0.0, -24.0, 0.0))
    }
}

/// Eine Fläche einer Figur, fertig in der Szene.
pub struct Blatt {
    ecken: [P3; 4],
    uv: [[f32; 2]; 4],
    normale: P3,
    bild: usize,
}

fn mittel(p: impl ExactSizeIterator<Item = P3>) -> P3 {
    let n = p.len().max(1) as f32;
    p.fold([0.0; 3], |a, b| std::array::from_fn(|i| a[i] + b[i] / n))
}

/// Sammelt die Flächen von `teil` und allem darunter; `merke` erfährt die Lage jedes Teils.
pub fn sammle(teil: &ModelPart, name: &str, m: Lage, bild: usize, aus: &mut Vec<Blatt>, merke: &mut dyn FnMut(&str, Lage)) {
    if !teil.visible {
        return;
    }
    let m = m
        .mal(Lage::schieben(teil.x, teil.y, teil.z))
        .mal(Lage::drehen(2, teil.z_rot))
        .mal(Lage::drehen(1, teil.y_rot))
        .mal(Lage::drehen(0, teil.x_rot))
        .mal(Lage::groesse(teil.x_scale, teil.y_scale, teil.z_scale));
    merke(name, m);
    if !teil.skip_draw {
        aus.extend(teil.polygons.iter().map(|p| Blatt {
            ecken: p.vertices.map(|v| m.ort(v.pos)),
            uv: p.vertices.map(|v| [v.u.clamp(0.0, 1.0), v.v.clamp(0.0, 1.0)]),
            normale: m.richtung(p.normal),
            bild,
        }));
    }
    for (n, kind) in teil.children() {
        sammle(kind, n, m, bild, aus, merke);
    }
}

/// Ein Würfel mit ganzer Blocktextur auf jeder Seite; `bilder`: vorne, Seiten, oben.
pub fn wuerfel(m: Lage, von: P3, bis: P3, bilder: [usize; 3], aus: &mut Vec<Blatt>) {
    let ([x0, y0, z0], [x1, y1, z1]) = (von, bis);
    for (e, n, bild) in [
        ([[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], [0.0, 0.0, -1.0], bilder[0]),
        ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0], bilder[1]),
        ([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1.0, 0.0, 0.0], bilder[1]),
        ([[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]], [1.0, 0.0, 0.0], bilder[1]),
        ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0], bilder[2]),
    ] {
        let ecken = e.map(|p| m.ort(p));
        aus.push(Blatt {
            ecken,
            uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            normale: m.richtung(n),
            bild,
        });
    }
}

/// Stellt die Flächen auf die offene Bühne. `bilder` sind Textur und Ersatzfarbe.
pub fn stelle(blaetter: &[Blatt], bilder: &[(String, P3)]) {
    crate::buehne::mit(|b| {
        let arten: Vec<_> = bilder
            .iter()
            .map(|(name, ersatz)| {
                let mut stoff = crate::buehne::stoffart(name, true);
                stoff.rau = stoff.rau.max(0.45);
                // Skins haben harte Farbkanten, die sollen keine Furchen werfen.
                let furchen = if name.contains("block/") { 1.0 } else { 0.12 };
                (b.bild(name), if name.is_empty() { *ersatz } else { [1.0; 3] }, furchen, stoff)
            })
            .collect();
        b.fest.extend(blaetter.iter().map(|q| {
            let (bild, farbe, alpha, stoff) = arten[q.bild];
            crate::buehne::Quad { p: q.ecken, n: q.normale, uv: q.uv, bild, farbe, alpha, stoff }
        }));
    });
}

/// Sucht einen Teil irgendwo im Baum.
pub fn teil<'a>(m: &'a mut ModelPart, name: &str) -> Option<&'a mut ModelPart> {
    if m.get_child(name).is_some() {
        return m.get_child_mut(name);
    }
    m.children_mut().find_map(|(_, c)| teil(c, name))
}

/// Dreht einen Teil zusätzlich zu seiner Grundhaltung.
pub fn beuge(m: &mut ModelPart, name: &str, x: f32, y: f32, z: f32) {
    if let Some(t) = teil(m, name) {
        t.reset_pose();
        t.offset_rotation([x, y, z]);
    }
}

/// Neigt Rumpf, Kopf und Arme gemeinsam um die Hüfte (12 Texel unter dem Hals) nach vorne.
pub fn oberkoerper(m: &mut ModelPart, w: f32) {
    let (s, c) = w.sin_cos();
    for n in ["body", "head", "right_arm", "left_arm"] {
        if let Some(t) = m.get_child_mut(n) {
            let p = t.initial_pose();
            // Abstand zur Hüfte, gedreht: oben wandert nach vorne (-z).
            let (y, z) = (p.y - 12.0, p.z);
            t.y = 12.0 + y * c - z * s;
            t.z = y * s + z * c;
            if n == "body" {
                t.x_rot = p.x_rot + w;
            }
        }
    }
}

/// Ein Arm oder Bein: Name, Name des Gelenks, Ansatz, Ecke der Textur und der zweiten Schicht,
/// linke Kante, obere Kante und Breite des Kastens.
struct Glied {
    name: &'static str,
    gelenk: &'static str,
    ansatz: [f32; 2],
    tex: [f32; 2],
    tex2: [f32; 2],
    x: f32,
    y: f32,
    breit: f32,
}
fn glieder(schmal: bool) -> [Glied; 4] {
    let b = if schmal { 3.0 } else { 4.0 };
    [
        Glied { name: "right_arm", gelenk: "right_hand", ansatz: [-5.0, 2.0], tex: [40.0, 16.0], tex2: [40.0, 32.0], x: 1.0 - b, y: -2.0, breit: b },
        Glied { name: "left_arm", gelenk: "left_hand", ansatz: [5.0, 2.0], tex: [32.0, 48.0], tex2: [48.0, 48.0], x: -1.0, y: -2.0, breit: b },
        Glied { name: "right_leg", gelenk: "right_foot", ansatz: [-1.9, 12.0], tex: [0.0, 16.0], tex2: [0.0, 32.0], x: -2.0, y: 0.0, breit: 4.0 },
        Glied { name: "left_leg", gelenk: "left_foot", ansatz: [1.9, 12.0], tex: [16.0, 48.0], tex2: [0.0, 48.0], x: -2.0, y: 0.0, breit: 4.0 },
    ]
}

impl Glied {
    /// Der gebogene Schlauch: zwölf Texel lang, um die Mitte herum weich um `knick` gebeugt.
    fn male(&self, m: &Lage, knick: f32, bild: usize, aus: &mut Vec<Blatt>) {
        const RINGE: [f32; 11] = [0.0, 3.0, 3.8, 4.6, 5.4, 6.2, 7.0, 7.8, 8.6, 9.4, 12.0];
        let winkel = |s: f32| knick * crate::szene::weich((s - 3.0) / 6.4);
        let (mut y, mut z) = (self.y, 0.0);
        let mut achse = Vec::with_capacity(RINGE.len());
        for (i, s) in RINGE.into_iter().enumerate() {
            if i > 0 {
                // In kleinen Schritten dem Bogen nach.
                let ds = (s - RINGE[i - 1]) / 4.0;
                for j in 0..4 {
                    let w = winkel(RINGE[i - 1] + ds * (j as f32 + 0.5));
                    (y, z) = (y + w.cos() * ds, z + w.sin() * ds);
                }
            }
            achse.push((s, y, z, winkel(s)));
        }
        let (d, b) = (4.0, self.breit);
        for (schicht, dick, [u, v]) in [(0, 0.0, self.tex), (1, 0.25, self.tex2)] {
            let ecke = |i: usize, rechts: bool, hinten: bool| {
                let (s, y, z, w) = achse[i];
                let q = if hinten { d / 2.0 + dick } else { -d / 2.0 - dick };
                let laengs = if s == 0.0 { -dick } else if s == 12.0 { dick } else { 0.0 };
                let x = if rechts { self.x + b + dick } else { self.x - dick };
                [x, y - w.sin() * q + w.cos() * laengs, z + w.cos() * q + w.sin() * laengs]
            };
            // Zwei Ecken eines Rings, oben und unten, mit ihrem Streifen in der Textur.
            let seiten = [
                ((false, false), (true, false), u + d, u + d + b),
                ((true, true), (false, true), u + 2.0 * d + b, u + 2.0 * d + 2.0 * b),
                ((false, true), (false, false), u, u + d),
                ((true, false), (true, true), u + d + b, u + 2.0 * d + b),
            ];
            let mut neu = |e: [P3; 4], uv: [[f32; 2]; 4], stueck: usize| {
                let (_, ya, za, _) = achse[stueck];
                let (_, yb, zb, _) = achse[stueck + 1];
                let innen = [self.x + b / 2.0, (ya + yb) / 2.0, (za + zb) / 2.0];
                let ecken = e.map(|p| m.ort(p));
                let mitte = mittel(ecken.into_iter());
                let (p, q) = (minus(ecken[2], ecken[0]), minus(ecken[3], ecken[1]));
                let n = [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
                let l = laenge(n).max(1e-9) * punkt(n, minus(mitte, m.ort(innen))).signum();
                aus.push(Blatt { ecken, uv: uv.map(|t| t.map(|c| c / 64.0)), normale: n.map(|c| c / l), bild });
            };
            for i in 0..RINGE.len() - 1 {
                let (v0, v1) = (v + d + RINGE[i], v + d + RINGE[i + 1]);
                for (l, r, u0, u1) in seiten {
                    neu(
                        [ecke(i, l.0, l.1), ecke(i, r.0, r.1), ecke(i + 1, r.0, r.1), ecke(i + 1, l.0, l.1)],
                        [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
                        i,
                    );
                }
            }
            let n = RINGE.len() - 1;
            for (i, stueck, u) in [(0, 0, u + d), (n, n - 1, u + d + b)] {
                neu(
                    [ecke(i, false, true), ecke(i, true, true), ecke(i, true, false), ecke(i, false, false)],
                    [[u, v], [u + b, v], [u + b, v + d], [u, v + d]],
                    stueck,
                );
            }
            let _ = schicht;
        }
    }
}

/// Der Spieler auf der üblichen 64x64-Skin-Textur. Arme und Beine sind hier nur Gelenke;
/// [`male_glieder`] zieht den Skin als weichen Schlauch darüber.
pub fn spieler(schmal: bool) -> ModelPart {
    let mut m = MeshDefinition::new();
    let w = m.root();
    // Kasten und die zweite Schicht des Skins darüber.
    let doppelt = |(u, v): (i32, i32), (u2, v2): (i32, i32), o: P3, s: P3, dick: f32| {
        CubeListBuilder::create()
            .tex_offs(u, v)
            .add_box(o, s)
            .tex_offs(u2, v2)
            .add_box_with(o, s, CubeDeformation::new(dick))
    };
    m.add_or_replace_child(w, "head", doppelt((0, 0), (32, 0), [-4.0, -8.0, -4.0], [8.0; 3], 0.5), PartPose::ZERO);
    m.add_or_replace_child(w, "body", doppelt((16, 16), (16, 32), [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], 0.25), PartPose::ZERO);
    for g in glieder(schmal) {
        let oben = m.add_or_replace_child(w, g.name, CubeListBuilder::create(), PartPose::offset(g.ansatz[0], g.ansatz[1], 0.0));
        m.add_or_replace_child(oben, g.gelenk, CubeListBuilder::create(), PartPose::offset(0.0, 6.0 + g.y, 0.0));
    }
    LayerDefinition::create(m, 64, 64).bake_root()
}

/// Ein Cape hängt am Rumpf `m`. `winkel` sagt für jede Stelle (0 oben, 1 unten), wie weit der Stoff
/// vom Rücken absteht. `bilder` sind das Bild des Spiels und bei einem Foto seine sechs Kacheln.
pub fn umhang(m: &Lage, winkel: &dyn Fn(f32) -> f32, ab: usize, foto: bool, aus: &mut Vec<Blatt>) {
    const N: usize = 24;
    let mut p = [0.0f32, 2.0];
    let punkte: Vec<([f32; 2], f32)> = (0..=N)
        .map(|i| {
            let w = winkel(i as f32 / N as f32);
            let hier = p;
            p = [p[0] + 16.0 / N as f32 * w.cos(), p[1] + 16.0 / N as f32 * w.sin()];
            (hier, w)
        })
        .collect();
    for i in 0..N {
        let ([y0, z0], w) = punkte[i];
        let ([y1, z1], _) = punkte[i + 1];
        let f = [i as f32 / N as f32, (i + 1) as f32 / N as f32];
        // Außen das Bild, innen das Futter, jeweils in zwei Hälften.
        for (aussen, spalte) in [(true, 0), (true, 1), (false, 0), (false, 1)] {
            let dick = if aussen { 1.0 } else { 0.0 };
            let (dy, dz) = (-w.sin() * dick, w.cos() * dick);
            let (x0, x1) = (5.0 - 5.0 * spalte as f32, -5.0 * spalte as f32);
            // Von hinten gesehen ist links, was am Körper x = +5 ist.
            let ecken = [[x0, y0 + dy, z0 + dz], [x1, y0 + dy, z0 + dz], [x1, y1 + dy, z1 + dz], [x0, y1 + dy, z1 + dz]].map(|e| m.ort(e));
            let (bild, u, v) = if aussen && foto {
                let k = i * 3 / N;
                (ab + 1 + k * 2 + spalte, [0.6 / 64.0, 59.4 / 64.0], f.map(|f| (f * 3.0 - k as f32).clamp(0.01, 0.99)))
            } else {
                let u = if aussen { [1.0 + 5.0 * spalte as f32, 6.0 + 5.0 * spalte as f32] } else { [22.0 - 5.0 * spalte as f32, 17.0 - 5.0 * spalte as f32] };
                (ab, u.map(|u| u / 64.0), f.map(|f| (1.0 + 16.0 * f) / 32.0))
            };
            aus.push(Blatt {
                ecken,
                uv: [[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]],
                normale: m.richtung(if aussen { [0.0, -w.sin(), w.cos()] } else { [0.0, w.sin(), -w.cos()] }),
                bild,
            });
        }
    }
}
/// Hängt der Figur ihr Cape um, wenn sie eines trägt. `hebt` sagt, wie stark der Stoff weht.
pub fn ziehe_cape_an(rumpf: Option<&Lage>, zeit: f32, hebt: f32, bilder: &mut Vec<(String, P3)>, aus: &mut Vec<Blatt>) {
    use crate::cape::{bild::Stueck, getragen, klub::ort};
    let (Some(rumpf), Some(c)) = (rumpf, getragen()) else { return };
    let ab = bilder.len();
    let foto = c.foto;
    bilder.push((ort(&c.id, Stueck::Grund), [0.3; 3]));
    if foto {
        bilder.extend((0..6).map(|k| (ort(&c.id, Stueck::Kachel(k)), [0.3; 3])));
    }
    let welle = |s: f32| 0.10 + hebt + (0.10 + 0.25 * hebt) * s * (zeit * (1.9 + 3.0 * hebt) - s * 5.0).sin();
    umhang(rumpf, &welle, ab, foto, aus);
}

/// Sammelt den ganzen Spieler und gibt zurück, wo sein Kopf und sein Rumpf sind.
pub fn sammle_spieler(m: &mut ModelPart, schmal: bool, lage: Lage, bild: usize, aus: &mut Vec<Blatt>) -> (Option<Lage>, Option<Lage>) {
    let mut rumpf = None;
    let mut kopf = None;
    let alle = glieder(schmal);
    let mut wo = [None; 4];
    sammle(m, "", lage, bild, aus, &mut |n, l| {
        if n == "head" {
            kopf = Some(l);
        } else if n == "body" {
            rumpf = Some(l);
        }
        if let Some(i) = alle.iter().position(|g| g.name == n) {
            wo[i] = Some(l);
        }
    });
    for (g, l) in alle.iter().zip(wo) {
        if let Some(l) = l {
            let knick = teil(m, g.gelenk).map_or(0.0, |t| t.x_rot);
            g.male(&l, knick, bild, aus);
        }
    }
    (kopf, rumpf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_spieler_steht_auf_den_fuessen_und_schaut_her() {
        for knick in [0.0, 1.4] {
            let mut b = Vec::new();
            let mut m = spieler(false);
            beuge(&mut m, "right_foot", knick, 0.0, 0.0);
            let kopf = sammle_spieler(&mut m, false, Lage::figur([2.0, 0.0, 1.0], 0.0, 0.0, 0.9375), 0, &mut b).0.unwrap();
            let kopf = kopf.ort([0.0, -4.0, -4.0]);
            let y = |f: fn(f32, f32) -> f32, s: f32| b.iter().flat_map(|b| b.ecken).map(|e| e[1]).fold(s, f);
            assert!(y(f32::min, 9.0).abs() < 0.03 && (y(f32::max, 0.0) - 1.9).abs() < 0.06);
            assert!(kopf[2] < 0.8 && (kopf[1] - 1.64).abs() < 0.05, "{kopf:?}");
            assert!(b.iter().all(|b| (laenge(b.normale) - 1.0).abs() < 1e-3));
            // Kopf und Rumpf, dazu vier Schläuche aus zehn Stücken mit zwei Kappen, alles doppelt.
            assert_eq!(b.len(), 2 * (2 * 6 + 4 * (10 * 4 + 2)));
            assert!(b.iter().flat_map(|b| b.uv).flatten().all(|c| (0.0..=1.0).contains(&c)));
        }
    }

    /// Ein gerader Schlauch zeigt an jeder Seite dasselbe Bild wie der gewöhnliche Kasten.
    #[test]
    fn der_schlauch_traegt_den_skin_wie_der_kasten() {
        let g = &glieder(false)[2];
        let mut schlauch = Vec::new();
        g.male(&Lage::schieben(0.0, 0.0, 0.0), 0.0, 0, &mut schlauch);
        let mut m = MeshDefinition::new();
        let w = m.root();
        m.add_or_replace_child(w, "k", CubeListBuilder::create().tex_offs(0, 16).add_box([-2.0, 0.0, -2.0], [4.0, 12.0, 4.0]), PartPose::ZERO);
        let mut kasten = Vec::new();
        sammle(&LayerDefinition::create(m, 64, 64).bake_root(), "", Lage::schieben(0.0, 0.0, 0.0), 0, &mut kasten, &mut |_, _| {});
        // Jede Ecke des Kastens findet sich mit derselben Stelle der Textur im Schlauch wieder.
        for k in kasten.iter().filter(|k| k.normale[1].abs() < 0.5) {
            for (e, uv) in k.ecken.iter().zip(k.uv) {
                assert!(
                    schlauch.iter().filter(|s| punkt(s.normale, k.normale) > 0.9).any(|s| s
                        .ecken
                        .iter()
                        .zip(s.uv)
                        .any(|(f, vw)| laenge(minus(*e, *f)) < 0.01 && (uv[0] - vw[0]).abs() < 1e-4 && (uv[1] - vw[1]).abs() < 1e-4)),
                    "{:?} {e:?} {uv:?}",
                    k.normale
                );
            }
        }
    }

    #[test]
    fn eine_drehung_nach_links_zeigt_nach_links() {
        let m = Lage::figur([0.0; 3], 0.6, 0.0, 1.0);
        assert!(m.ort([0.0, 0.0, -16.0])[0] < -0.4);
    }
}
