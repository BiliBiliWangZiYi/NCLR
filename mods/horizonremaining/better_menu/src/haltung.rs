//! Körperhaltungen als Zahlen, damit sie weich ineinander übergehen, und der Weg vom Aufprall in
//! der Eishalle bis zum Stehen.
use crate::figuren::{Lage, beuge, oberkoerper};
use crate::szene::{P3, weich};
use mod_api::ModelPart;

/// Winkel im Bogenmaß; `hoch` in Blöcken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haltung {
    pub kopf: P3,
    /// Rechts, links.
    pub arme: [P3; 2],
    pub haende: [f32; 2],
    pub beine: [P3; 2],
    pub fuesse: [f32; 2],
    pub rumpf: f32,
    /// Kippt die ganze Figur um ihre Mitte; negativ nach hinten auf den Rücken.
    pub neig: f32,
    pub hoch: f32,
}

const fn null() -> Haltung {
    Haltung { kopf: [0.0; 3], arme: [[0.0; 3]; 2], haende: [0.0; 2], beine: [[0.0; 3]; 2], fuesse: [0.0; 2], rumpf: 0.0, neig: 0.0, hoch: 0.0 }
}

impl Haltung {
    pub fn misch(self, b: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let m = |a: f32, b: f32| a + (b - a) * t;
        let p = |a: P3, b: P3| std::array::from_fn(|i| m(a[i], b[i]));
        Self {
            kopf: p(self.kopf, b.kopf),
            arme: [p(self.arme[0], b.arme[0]), p(self.arme[1], b.arme[1])],
            haende: [m(self.haende[0], b.haende[0]), m(self.haende[1], b.haende[1])],
            beine: [p(self.beine[0], b.beine[0]), p(self.beine[1], b.beine[1])],
            fuesse: [m(self.fuesse[0], b.fuesse[0]), m(self.fuesse[1], b.fuesse[1])],
            rumpf: m(self.rumpf, b.rumpf),
            neig: m(self.neig, b.neig),
            hoch: m(self.hoch, b.hoch),
        }
    }
    /// Stellt das Modell so hin und sagt, wo es steht.
    pub fn stelle(&self, m: &mut ModelPart, ort: P3, dreh: f32, mass: f32) -> Lage {
        let mut b = |n: &str, [x, y, z]: P3| beuge(m, n, x, y, z);
        b("head", self.kopf);
        b("right_arm", self.arme[0]);
        b("left_arm", self.arme[1]);
        b("right_hand", [self.haende[0], 0.0, 0.0]);
        b("left_hand", [self.haende[1], 0.0, 0.0]);
        b("right_leg", self.beine[0]);
        b("left_leg", self.beine[1]);
        b("right_foot", [self.fuesse[0], 0.0, 0.0]);
        b("left_foot", [self.fuesse[1], 0.0, 0.0]);
        oberkoerper(m, self.rumpf);
        Lage::figur([ort[0], ort[1] + self.hoch, ort[2]], dreh, 0.0, mass)
            .mal(Lage::schieben(0.0, 10.0, 0.0))
            .mal(Lage::drehen(0, self.neig))
            .mal(Lage::schieben(0.0, -10.0, 0.0))
    }
}

/// Steht locker da, das Gewicht auf einem Bein, eine Hand in der Hüfte.
pub fn steht(zeit: f32, blick: f32, nick: f32) -> Haltung {
    let sin = |tempo: f32| (zeit * tempo).sin();
    Haltung {
        kopf: [nick, blick, sin(0.6) * 0.03],
        arme: [[0.10 + sin(1.3) * 0.03, 0.0, 0.08], [0.30, 0.0, -0.62]],
        haende: [-0.18, -1.35],
        beine: [[-0.16, 0.10, 0.05], [0.05, -0.12, -0.05]],
        fuesse: [0.22, 0.0],
        rumpf: -0.03 + sin(1.3) * 0.01,
        ..null()
    }
}

/// Fällt auf dem Rücken: Arme und Beine wehen nach oben, der Blick auch.
pub fn faellt(zeit: f32) -> Haltung {
    let sin = |tempo: f32, phase: f32| (zeit * tempo + phase).sin();
    Haltung {
        kopf: [0.18 + sin(2.1, 0.0) * 0.06, sin(1.1, 0.4) * 0.25, sin(1.7, 0.0) * 0.07],
        arme: [[-1.35 + sin(4.1, 0.0) * 0.20, 0.0, 0.62 + sin(3.3, 1.0) * 0.12], [-1.20 + sin(4.4, 1.7) * 0.20, 0.0, -0.66 + sin(3.6, 2.0) * 0.12]],
        haende: [-0.35 + sin(4.7, 0.6) * 0.18, -0.45 + sin(4.2, 2.6) * 0.18],
        beine: [[-0.95 + sin(3.5, 0.0) * 0.16, 0.0, 0.14], [-0.55 + sin(3.8, 2.0) * 0.16, 0.0, -0.14]],
        fuesse: [0.80 + sin(4.2, 1.0) * 0.14, 0.45 + sin(4.0, 2.5) * 0.14],
        rumpf: -0.10,
        neig: -1.38 + sin(1.3, 0.0) * 0.07,
        hoch: 0.0,
    }
}

/// Alle Viere von sich gestreckt auf dem Eis.
fn liegt() -> Haltung {
    Haltung {
        kopf: [-0.04, 0.25, 0.0],
        arme: [[-0.05, 0.0, 1.25], [-0.05, 0.0, -1.05]],
        haende: [-0.10, -0.05],
        beine: [[0.0, 0.0, 0.26], [0.0, 0.0, -0.18]],
        neig: -std::f32::consts::FRAC_PI_2,
        hoch: -0.69,
        ..null()
    }
}
/// Hat sich aufgesetzt und stützt sich hinten ab.
fn sitzt() -> Haltung {
    Haltung {
        kopf: [0.30, 0.0, 0.0],
        arme: [[0.55, 0.0, 0.22], [0.60, 0.0, -0.22]],
        haende: [0.0, 0.0],
        beine: [[-1.50, 0.0, 0.14], [-1.20, 0.0, -0.10]],
        fuesse: [0.05, 0.75],
        rumpf: -0.16,
        hoch: -0.58,
        ..null()
    }
}
/// Hockt, eine Hand auf dem Knie.
fn hockt() -> Haltung {
    Haltung {
        kopf: [0.15, 0.0, 0.0],
        arme: [[-0.85, 0.0, 0.0], [0.20, 0.0, -0.35]],
        haende: [-0.30, -0.10],
        beine: [[-1.45, 0.0, 0.08], [-0.75, 0.0, -0.08]],
        fuesse: [1.45, 1.75],
        rumpf: 0.42,
        hoch: -0.33,
        ..null()
    }
}
/// Klopft sich das Eis ab: erst Brust und Bauch, dann die Arme, dann schüttelt er den Kopf.
fn klopft(t: f32) -> Haltung {
    let s = (t * 17.0).sin();
    let kopf = weich((t - 0.95) / 0.12) * (1.0 - weich((t - 1.40) / 0.15));
    let brust = Haltung {
        kopf: [0.42, 0.0, 0.0],
        arme: [[-0.72 + s * 0.20, -0.55, 0.0], [-0.62 - s * 0.20, 0.55, 0.0]],
        haende: [-1.15 + s * 0.22, -1.20 - s * 0.22],
        rumpf: 0.14,
        ..steht(0.0, 0.0, 0.0)
    };
    let arm = Haltung {
        kopf: [0.32, 0.45, 0.0],
        arme: [[-0.95 + s * 0.16, -0.85, 0.0], [-0.55, 0.10, -0.12]],
        haende: [-0.80 + s * 0.25, -0.55],
        ..brust
    };
    let mut h = brust.misch(arm, weich((t - 0.50) / 0.18));
    h.kopf = [h.kopf[0] * (1.0 - kopf), h.kopf[1] * (1.0 - kopf) + kopf * (t * 34.0).sin() * 0.42, kopf * (t * 34.0).cos() * 0.10];
    h
}

/// Wann er in der Halle aufschlägt, wann er sich abklopft und wann er fertig steht.
pub const AUFPRALL: f32 = 0.95;
pub const KLOPFEN: f32 = 3.33;
pub const STEHT: f32 = 4.93;

/// Die Haltung `t` Sekunden nach dem Betreten der Halle.
pub fn landung(t: f32, zeit: f32, blick: f32, nick: f32) -> Haltung {
    let s = t - AUFPRALL;
    if s < 0.0 {
        return faellt(zeit);
    }
    let mut h = faellt(zeit).misch(liegt(), s / 0.07);
    // Einmal kurz abprallen; Arme und Beine kommen dabei hinterher.
    let u = (s / 0.34).clamp(0.0, 1.0);
    let prall = 4.0 * u * (1.0 - u);
    h.hoch += prall * 0.17;
    for i in 0..2 {
        h.arme[i][0] -= prall * 0.50;
        h.beine[i][0] -= prall * 0.38;
    }
    h.kopf[0] += prall * 0.30;
    h = h.misch(sitzt(), weich((s - 0.95) / 0.60));
    h = h.misch(hockt(), weich((s - 1.60) / 0.40));
    h = h.misch(steht(zeit, 0.0, 0.25), weich((s - 1.98) / 0.42));
    h = h.misch(klopft((t - KLOPFEN).max(0.0)), weich((t - KLOPFEN) / 0.16));
    h.misch(steht(zeit, blick, nick), weich((t - STEHT + 0.25) / 0.25))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn er_faellt_auf_den_ruecken_und_steht_am_ende_wieder() {
        let bei = |t: f32| landung(t, t, 0.2, 0.1);
        assert!(bei(0.3).neig < -1.2 && (bei(AUFPRALL + 0.8).neig + 1.57).abs() < 0.02);
        let (a, b) = (bei(STEHT + 0.1), steht(STEHT + 0.1, 0.2, 0.1));
        assert!((a.kopf[1] - b.kopf[1]).abs() < 1e-4 && a.neig == 0.0 && a.hoch.abs() < 1e-4);
        // Nichts springt: von Bild zu Bild ändert sich die Lage nur wenig, außer beim Aufprall selbst.
        for i in 0..500 {
            let t = i as f32 * 0.01;
            if (t - AUFPRALL).abs() > 0.09 {
                let (a, b) = (bei(t), bei(t + 0.01));
                assert!((a.neig - b.neig).abs() < 0.06 && (a.hoch - b.hoch).abs() < 0.03, "{t}");
            }
        }
    }
}
