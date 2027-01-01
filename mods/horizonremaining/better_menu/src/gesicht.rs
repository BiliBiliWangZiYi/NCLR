//! Das Gesicht des Spielers. Welche Pixel Augen, Pupillen, Brauen und Mund sind, legt man im Spiel
//! selbst fest; bewegt werden genau diese Pixel des eigenen Skins, sonst wird nichts dazugemalt.
use crate::figuren::Lage;
use crate::szene::{Kamera, P3, minus, punkt, weich, zufall};

pub const AUGE: u8 = 1;
pub const PUPILLE: u8 = 2;
pub const BRAUE: u8 = 3;
pub const MUND: u8 = 4;
/// Farben für Brauen; die erste heißt: so wie im Skin.
pub const BRAUENFARBEN: [(&str, &str, u32); 5] =
    [("Skin", "Skin", 0), ("Grau", "Grey", 0x4A4648), ("Schwarz", "Black", 0x141216), ("Braun", "Brown", 0x5A3A22), ("Blond", "Blond", 0xC9A050)];

/// Die acht mal acht Pixel der Gesichtsseite, zeilenweise von oben links.
#[derive(Clone, Debug, PartialEq)]
pub struct Maske {
    pub feld: [u8; 64],
    pub brauenfarbe: usize,
}

impl Maske {
    pub fn leer() -> Self {
        Self { feld: [0; 64], brauenfarbe: 0 }
    }
    /// Der Vorschlag für den Panda-Skin.
    pub fn panda() -> Self {
        let mut m = Self::leer();
        for (x, y, art) in [(1, 4, AUGE), (2, 4, PUPILLE), (5, 4, PUPILLE), (6, 4, AUGE), (3, 6, MUND), (4, 6, MUND)] {
            m.feld[y * 8 + x] = art;
        }
        m
    }
    pub fn lies(text: &str) -> Option<Self> {
        let mut m = Self::leer();
        let mut zeilen = text.lines();
        for y in 0..8 {
            let z = zeilen.next()?.trim();
            for (x, c) in z.chars().take(8).enumerate() {
                m.feld[y * 8 + x] = ".APBM".find(c)? as u8;
            }
        }
        m.brauenfarbe = zeilen.next().and_then(|z| z.trim().parse().ok()).filter(|n| *n < BRAUENFARBEN.len()).unwrap_or(0);
        Some(m)
    }
    pub fn text(&self) -> String {
        let mut t = String::new();
        for z in self.feld.chunks(8) {
            t.extend(z.iter().map(|a| b".APBM"[*a as usize] as char));
            t.push('\n');
        }
        t + &self.brauenfarbe.to_string() + "\n"
    }
    fn art(&self, x: i32, y: i32) -> Option<u8> {
        ((0..8).contains(&x) && (0..8).contains(&y)).then(|| self.feld[(y * 8 + x) as usize])
    }
    /// Zusammenhängende Flecken aus den genannten Arten.
    fn flecken(&self, arten: &[u8]) -> Vec<Fleck> {
        let mut offen: Vec<bool> = self.feld.iter().map(|a| arten.contains(a)).collect();
        let mut alle = Vec::new();
        for i in 0..64 {
            if !offen[i] {
                continue;
            }
            offen[i] = false;
            let mut zellen = vec![(i as i32 % 8, i as i32 / 8)];
            let mut n = 0;
            while n < zellen.len() {
                let (x, y) = zellen[n];
                for (a, b) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    if self.art(a, b).is_some() && offen[(b * 8 + a) as usize] {
                        offen[(b * 8 + a) as usize] = false;
                        zellen.push((a, b));
                    }
                }
                n += 1;
            }
            alle.push(Fleck { zellen });
        }
        alle
    }
    /// Das nächste gewöhnliche Hautpixel, zuerst in den genannten Richtungen.
    fn haut(&self, x: i32, y: i32) -> (i32, i32) {
        (1..8)
            .find_map(|n| NACHBARN.iter().map(|(a, b)| (x + a * n, y + b * n)).find(|(a, b)| self.art(*a, *b) == Some(0)))
            .unwrap_or((x, y))
    }
}

struct Fleck {
    zellen: Vec<(i32, i32)>,
}
impl Fleck {
    fn von_bis(&self) -> ([f32; 2], [f32; 2]) {
        let mut a = [8.0f32; 2];
        let mut b = [0.0f32; 2];
        for (x, y) in &self.zellen {
            a = [a[0].min(*x as f32), a[1].min(*y as f32)];
            b = [b[0].max(*x as f32 + 1.0), b[1].max(*y as f32 + 1.0)];
        }
        (a, b)
    }
}

/// Wo zuerst nach Haut gesucht wird.
const NACHBARN: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

/// Was gerade im Gesicht vorgeht; null ist das Gesicht, wie es im Skin steht.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Miene {
    /// 0 offen, 1 zu.
    pub lid: f32,
    /// Unteres Lid hebt sich beim Lachen.
    pub froh: f32,
    /// Blick nach rechts und nach unten, -1 bis 1.
    pub blick: [f32; 2],
    /// Brauen gehoben, und innen gesenkt (böse, negativ) oder gehoben (besorgt).
    pub braue: f32,
    pub neigung: f32,
    /// Mund offen, breiter, Winkel nach oben.
    pub auf: f32,
    pub breit: f32,
    pub laecheln: f32,
}

impl Miene {
    pub fn misch(self, b: Miene, t: f32) -> Miene {
        let m = |a: f32, b: f32| a + (b - a) * t.clamp(0.0, 1.0);
        Miene {
            lid: m(self.lid, b.lid),
            froh: m(self.froh, b.froh),
            blick: [m(self.blick[0], b.blick[0]), m(self.blick[1], b.blick[1])],
            braue: m(self.braue, b.braue),
            neigung: m(self.neigung, b.neigung),
            auf: m(self.auf, b.auf),
            breit: m(self.breit, b.breit),
            laecheln: m(self.laecheln, b.laecheln),
        }
    }
    pub fn lacht(self) -> Self {
        Miene { froh: 0.8, braue: 0.35, auf: 0.45, breit: 0.25, laecheln: 0.6, ..self }
    }
    pub fn selig(self) -> Self {
        Miene { lid: 1.0, braue: 0.15, neigung: 0.3, laecheln: 0.6, breit: 0.15, ..self }
    }
    pub fn staunt(self) -> Self {
        Miene { lid: 0.0, blick: [self.blick[0], -1.0], braue: 0.7, auf: 0.8, breit: -0.15, ..self }
    }
    pub fn erschrickt(self) -> Self {
        Miene { lid: 1.0, neigung: -0.4, laecheln: -0.3, ..self }
    }
    pub fn grummelt(self) -> Self {
        Miene { lid: 0.35, braue: -0.2, neigung: -0.9, laecheln: -0.45, ..self }
    }
}

/// Wie weit ein Gefühl da ist: es kommt in 0,15 s und geht nach `dauer` langsam.
pub fn gefuehl(zeit: f32, seit: f32, dauer: f32) -> f32 {
    let t = zeit - seit;
    if t < 0.0 { 0.0 } else { weich(t / 0.15) * (1.0 - weich((t - dauer) / 0.45)) }
}

/// Lidschlag: etwa alle vier Sekunden, manchmal zweimal hintereinander.
pub fn blinzeln(zeit: f32) -> f32 {
    let schlag = |t: f32| if (0.0..0.2).contains(&t) { (1.4 - (t / 0.1 - 1.0).abs() * 1.4).min(1.0) } else { 0.0 };
    let runde = (zeit / 3.9).floor();
    let n = runde.max(0.0) as u32;
    let t = zeit - runde * 3.9 - 0.4 - zufall(n + 77) * 2.6;
    schlag(t).max(if zufall(n + 99) < 0.2 { schlag(t - 0.3) } else { 0.0 })
}

/// Ruhige Regungen: blinzeln, ab und zu die Brauen heben, selten gähnen.
pub fn leerlauf(zeit: f32, blick: [f32; 2]) -> Miene {
    let m = Miene { blick, lid: blinzeln(zeit), braue: (zeit * 0.43).sin().max(0.0).powi(12) * 0.5, ..Miene::default() };
    let t = zeit % 95.0 - 60.0;
    let gaehnt = weich(t / 0.8) * (1.0 - weich((t - 2.0) / 0.7));
    m.misch(Miene { lid: 1.0, braue: 0.5, auf: 1.0, ..m }, gaehnt)
}

/// Um so viele Texel liegt jede neue Schicht vor der vorigen: gerade genug, damit nichts flimmert.
const SCHICHT: f32 = 0.03;

struct Maler<'a> {
    schicht: f32,
    kopf: &'a Lage,
    skin: &'a str,
}
impl Maler<'_> {
    /// Legt ein Viereck auf das Gesicht.
    fn raeumlich(&self, p: [[f32; 2]; 4], bild: &str, uv: [[f32; 2]; 4], farbe: P3, vor: f32) {
        crate::buehne::mit(|b| {
            let nr = b.bild(bild);
            let mut stoff = crate::buehne::stoffart(bild, true);
            stoff.extra = crate::buehne::OHNE_SCHATTEN;
            if bild.is_empty() {
                stoff.art = crate::buehne::FLACH;
            }
            b.fest.push(crate::buehne::Quad {
                p: p.map(|[x, y]| self.kopf.ort([x - 4.0, y - 8.0, -4.0 - self.schicht - vor])),
                n: self.kopf.richtung([0.0, 0.0, -1.0]),
                uv,
                bild: nr,
                farbe,
                alpha: 0.0,
                stoff,
            });
        });
    }
    /// Malt das Skin-Pixel `von` (davon den Ausschnitt `teil`) auf die Ecken `p` im 8x8-Raster.
    fn pixel(&mut self, von: (i32, i32), teil: [f32; 4], p: [[f32; 2]; 4], dunkel: f32) {
        self.schicht += SCHICHT;
        for (hut, spalte) in [(false, 8.0), (true, 40.0)] {
            let u = |t: f32| (spalte + von.0 as f32 + t.clamp(0.03, 0.97)) / 64.0;
            let v = |t: f32| (8.0 + von.1 as f32 + t.clamp(0.03, 0.97)) / 64.0;
            let uv = [[u(teil[0]), v(teil[1])], [u(teil[2]), v(teil[1])], [u(teil[2]), v(teil[3])], [u(teil[0]), v(teil[3])]];
            // Beide Schichten des Skins liegen genau auf der Haut, sonst schweben die Augen vor dem Gesicht.
            self.raeumlich(p, self.skin, uv, [dunkel; 3], if hut { SCHICHT / 2.0 } else { 0.0 });
        }
    }
    fn eck(&mut self, von: (i32, i32), [x0, y0, x1, y1]: [f32; 4], dunkel: f32) {
        if x1 - x0 > 0.01 && y1 - y0 > 0.01 {
            self.pixel(von, [0.0, 0.0, 1.0, 1.0], [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], dunkel);
        }
    }
}

/// Bewegt die festgelegten Teile des Gesichts.
pub fn zeichne(k: &Kamera, kopf: &Lage, skin: &str, maske: &Maske, m: &Miene) {
    let vorne = kopf.ort([0.0, -4.0, -4.0]);
    if punkt(minus(k.ort, vorne), minus(vorne, kopf.ort([0.0, -4.0, 0.0]))) <= 0.0 {
        return;
    }
    let mut p = Maler { schicht: 0.0, kopf, skin };
    let voll = |x: i32, y: i32| [x as f32, y as f32, x as f32 + 1.0, y as f32 + 1.0];

    // Alles springt in ganzen Pixeln wie im Spiel, nichts wird gedehnt oder verschmiert.
    let schritt = |v: f32| if v > 0.42 { 1 } else if v < -0.42 { -1 } else { 0 };
    for f in maske.flecken(&[AUGE, PUPILLE]) {
        let pupillen: Vec<_> = f.zellen.iter().copied().filter(|(x, y)| maske.art(*x, *y) == Some(PUPILLE)).collect();
        let schub = [(schritt(m.blick[0]), 0), (0, schritt(m.blick[1]))];
        for (dx, dy) in schub {
            // Eine Pupille wandert nur, wenn dort noch Auge ist.
            if (dx, dy) == (0, 0) || pupillen.is_empty() || !pupillen.iter().all(|(x, y)| f.zellen.contains(&(x + dx, y + dy))) {
                continue;
            }
            for &(x, y) in &pupillen {
                p.eck((x + dx, y + dy), voll(x, y), 1.0);
            }
            for &(x, y) in &pupillen {
                p.eck((x, y), voll(x + dx, y + dy), 1.0);
            }
            break;
        }
        for &(x, y) in &f.zellen {
            let oben = f.zellen.iter().filter(|z| z.0 == x).map(|z| z.1).min().unwrap_or(y);
            let unten = f.zellen.iter().filter(|z| z.0 == x).map(|z| z.1).max().unwrap_or(y);
            // Halb zu gibt es nur bei Augen, die mehrere Pixel hoch sind.
            let zu = m.lid > 0.6 || (m.lid > 0.25 && y < unten && y == oben);
            if zu {
                p.eck(maske.haut(x, oben), voll(x, y), if y == unten { 0.62 } else { 1.0 });
            }
        }
    }

    for f in maske.flecken(&[MUND]) {
        let (a, b) = f.von_bis();
        let (x0, x1, y1) = (a[0] as i32, b[0] as i32 - 1, b[1] as i32 - 1);
        let quelle = f.zellen[0];
        let mut setze = |x: i32, y: i32| {
            if maske.art(x, y) == Some(0) {
                p.eck(quelle, voll(x, y), 1.0);
            }
        };
        // Offen: eine oder zwei Reihen mehr nach unten.
        let reihen = if m.auf > 0.7 { 2 } else { i32::from(m.auf > 0.3) };
        for y in 1..=reihen {
            for x in x0..=x1 {
                setze(x, y1 + y);
            }
        }
        // Lächeln und Schmollen: die Mundwinkel sitzen ein Pixel höher oder tiefer.
        let ecke = if m.laecheln > 0.3 { -1 } else { i32::from(m.laecheln < -0.25) };
        if ecke != 0 {
            setze(x0 - 1, y1 + ecke);
            setze(x1 + 1, y1 + ecke);
        }
    }

    let eigene = BRAUENFARBEN[maske.brauenfarbe].2;
    for f in maske.flecken(&[BRAUE]) {
        let (a, b) = f.von_bis();
        for &(x, y) in &f.zellen {
            p.eck(maske.haut(x, y), voll(x, y), 1.0);
        }
        // Das innere Ende zeigt zur Gesichtsmitte.
        let (mitte, innen_rechts) = ((a[0] + b[0]) / 2.0, a[0] + b[0] < 8.0);
        for &(x, y) in &f.zellen {
            let innen = (x as f32 + 0.5 > mitte) == innen_rechts;
            let hoch = i32::from(m.braue > 0.3) + if innen { schritt(m.neigung) } else { 0 };
            let y = (y - hoch).clamp(0, 7);
            if eigene == 0 {
                p.eck((x, y + hoch), voll(x, y), 1.0);
                continue;
            }
            let c = [16, 8, 0].map(|s| (eigene >> s & 255) as f32 / 255.0);
            let [x0, y0, x1, y1] = voll(x, y);
            let ecken = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            p.schicht += SCHICHT;
            p.raeumlich(ecken, "", [[0.0; 2]; 4], c, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn er_blinzelt_kurz_und_regelmaessig() {
        let zu = (0..6000).filter(|i| blinzeln(*i as f32 * 0.01) > 0.3).count();
        assert!((100..500).contains(&zu), "{zu}");
    }

    #[test]
    fn die_maske_laesst_sich_speichern() {
        let mut m = Maske::panda();
        m.brauenfarbe = 3;
        m.feld[17] = BRAUE;
        assert_eq!(Maske::lies(&m.text()), Some(m));
        assert_eq!(Maske::lies("kaputt"), None);
    }

    #[test]
    fn flecken_und_haut_stimmen() {
        let m = Maske::panda();
        let augen = m.flecken(&[AUGE, PUPILLE]);
        assert_eq!(augen.len(), 2);
        assert_eq!(augen[0].von_bis(), ([1.0, 4.0], [3.0, 5.0]));
        assert_eq!(m.haut(3, 6), (3, 5));
        assert_eq!(m.haut(1, 4), (1, 3));
        // Ist alles markiert, bleibt das Pixel selbst.
        let alles = Maske { feld: [MUND; 64], brauenfarbe: 0 };
        assert_eq!(alles.haut(3, 3), (3, 3));
    }
}
