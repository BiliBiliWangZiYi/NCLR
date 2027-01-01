//! The cloth: two strands from the shoulders down, tied to each other, in world space. Their
//! top ends follow the player; everything below lags behind, falls, and is pushed by the air.
use crate::Wahl;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub type V3 = [f64; 3];
/// Pieces a cape is divided into from top to bottom, one per texture row.
pub const TEILE: usize = 16;
/// How stiff the cloth is against being pulled askew.
const SCHERE: f64 = 0.024;
/// The longest simulated step.
const H: f64 = 1.0 / 120.0;

pub fn plus(a: V3, b: V3, f: f64) -> V3 {
    [a[0] + b[0] * f, a[1] + b[1] * f, a[2] + b[2] * f]
}
pub fn minus(a: V3, b: V3) -> V3 {
    plus(a, b, -1.0)
}
pub fn mal(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn kreuz(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn laenge(a: V3) -> f64 {
    mal(a, a).sqrt()
}
pub fn einheit(a: V3) -> V3 {
    let l = laenge(a);
    if l > 1e-9 { plus([0.0; 3], a, 1.0 / l) } else { [0.0, 1.0, 0.0] }
}
fn mitte(a: V3, b: V3, f: f64) -> V3 {
    plus(plus([0.0; 3], a, 1.0 - f), b, f)
}

/// From this far away (in blocks) a cape is the game's own, plain one; nobody sees the difference.
pub const FERN: f64 = 72.0;

/// Where a cape hangs right now.
#[derive(Clone, Copy, Debug)]
pub struct Halt {
    /// Both ends of the shoulder edge.
    pub oben: [V3; 2],
    /// Away from the back, and down along it; unit vectors.
    pub zurueck: V3,
    pub runter: V3,
}

/// Rows of the cloth, each its two edges.
pub type Reihen = [[V3; 2]; TEILE + 1];

pub struct Tuch {
    p: Reihen,
    vorher: Reihen,
    halt: Halt,
    wann: Instant,
    /// The last step's length; steps vary so that each picture ends exactly on its time.
    h: f64,
    zeit: f64,
    /// The wearer's speed, evened out: the game moves players in small jerks.
    tempo: V3,
    /// How far the waves have run down the cloth.
    lauf: f64,
    /// How often the ties are pulled straight in a step: less for a cape far away.
    runden: u32,
}

impl Tuch {
    fn neu(halt: Halt, jetzt: Instant, kennung: u64) -> Self {
        let p = glatt(&halt);
        // Everyone's wind starts somewhere else.
        Self { p, vorher: p, halt, wann: jetzt, h: H, tempo: [0.0; 3], lauf: (kennung % 89) as f64, zeit: (kennung % 997) as f64 * 1.37, runden: 10 }
    }

    fn weiter(&mut self, halt: Halt, jetzt: Instant, wahl: &Wahl) {
        let dt = jetzt.saturating_duration_since(self.wann).as_secs_f64();
        // At many hundred pictures a second the cloth needn't be worked out for each one.
        if dt < 0.002 {
            return;
        }
        let breit = laenge(minus(halt.oben[1], halt.oben[0]));
        let alt = laenge(minus(self.halt.oben[1], self.halt.oben[0]));
        // A teleport, another size, or a long time out of sight: hang it up again.
        if dt > 1.0 || laenge(minus(halt.oben[0], self.halt.oben[0])) > 6.0 || (breit - alt).abs() > 0.02 * breit {
            let zeit = self.zeit + dt;
            *self = Self { zeit, ..Self::neu(halt, jetzt, 0) };
            return;
        }
        self.wann = jetzt;
        let schritte = (dt.min(0.1) / H).ceil() as usize;
        let h = dt.min(0.1) / schritte as f64;
        let von = self.halt;
        for n in 1..=schritte {
            let f = n as f64 / schritte as f64;
            let hier = Halt {
                oben: [mitte(von.oben[0], halt.oben[0], f), mitte(von.oben[1], halt.oben[1], f)],
                zurueck: einheit(mitte(von.zurueck, halt.zurueck, f)),
                runter: einheit(mitte(von.runter, halt.runter, f)),
            };
            self.schritt(&hier, h, wahl);
        }
        self.halt = halt;
    }

    fn schritt(&mut self, halt: &Halt, h: f64, wahl: &Wahl) {
        self.zeit += h;
        let gleich = h / std::mem::replace(&mut self.h, h);
        let t = self.zeit;
        let breit = laenge(minus(halt.oben[1], halt.oben[0]));
        // The cape is 10 texels wide and 16 long.
        let glied = breit * 1.6 / TEILE as f64;
        let schwer = 16.0 * wahl.schwere;
        let zieht = 1.35 * wahl.schwung;
        let (boe, falten) = match wahl.wind {
            0 => (0.0, 0.0),
            1 => (0.12 + 0.12 * (t * 0.7).sin() * (t * 0.31).cos(), 0.7),
            _ => (1.1 + 0.6 * (t * 1.1).sin() * (t * 0.47).cos(), 2.6),
        };
        let richtung = (t * 0.05).sin() * 0.8;
        let luft = [boe * richtung.cos(), 0.0, boe * richtung.sin()];
        // How fast the wearer moves; the cloth's own swinging about that dies down.
        let traeger = plus([0.0; 3], minus(halt.oben[0], self.p[0][0]), 1.0 / h);
        self.tempo = plus(self.tempo, minus(traeger, self.tempo), (h * 12.0).min(1.0));
        let traeger = [self.tempo[0], traeger[1], self.tempo[2]];
        self.lauf += h * (1.6 + laenge(traeger).min(12.0) * 0.42);
        // The cloth goes along with most of every move; only the rest swings it.
        let ruck = minus(halt.oben[0], self.p[0][0]);
        let mit = [ruck[0] * 0.8, ruck[1] * 0.94, ruck[2] * 0.8];
        for reihe in self.p.iter_mut().chain(self.vorher.iter_mut()) {
            reihe.iter_mut().for_each(|p| *p = plus(*p, mit, 1.0));
        }
        for (i, reihe) in self.p.iter_mut().enumerate() {
            let s = i as f64 / TEILE as f64;
            for (k, p) in reihe.iter_mut().enumerate() {
                let v = plus([0.0; 3], minus(*p, self.vorher[i][k]), gleich);
                self.vorher[i][k] = *p;
                if i == 0 {
                    *p = halt.oben[k];
                    continue;
                }
                let tempo = plus([0.0; 3], plus(v, mit, 1.0), 1.0 / h);
                let mut a = [0.0, -schwer, 0.0];
                a = plus(a, luft, 3.0);
                // Up and down counts for less, or every jump would throw the cape about.
                a = plus(a, [tempo[0], tempo[1] * 0.15, tempo[2]], -zieht);
                a = plus(a, minus(traeger, tempo), 12.0);
                // Waves run down the cloth; fast air makes them quicker and bigger.
                let fahrt = laenge(tempo).min(12.0);
                let welle = (t * (2.6 + fahrt * 0.35) - s * 5.0 + k as f64 * 0.7).sin();
                a = plus(a, halt.zurueck, welle * s * falten * (1.0 + fahrt * 0.12));
                *p = plus(plus(*p, v, 1.0), a, h * h);
            }
        }
        let schraeg = (breit * breit + glied * glied).sqrt();
        for runde in 0..self.runden {
            for i in 1..=TEILE {
                for k in 0..2 {
                    // Never stretch, never fold sharply.
                    let anteil = if i == 1 { 1.0 } else { 0.5 };
                    self.zug((i - 1, k), (i, k), glied, anteil, 1.0, false);
                    if i >= 2 {
                        self.zug((i - 2, k), (i, k), glied * 1.8, if i == 2 { 1.0 } else { 0.5 }, 1.0, true);
                    }
                }
                self.zug((i, 0), (i, 1), breit, 0.5, 1.0, false);
                // Soft across, so the cape can also swing to the side; every other time is enough.
                if runde % 2 == 0 {
                    let anteil = if i == 1 { 1.0 } else { 0.5 };
                    self.zug((i - 1, 0), (i, 1), schraeg, anteil, SCHERE, false);
                    self.zug((i - 1, 1), (i, 0), schraeg, anteil, SCHERE, false);
                }
            }
            if runde % 2 == 1 {
                self.ruecken(halt, breit);
            }
        }
        // What the ties left over: from the top down, exactly one piece's length.
        for i in 1..=TEILE {
            for k in 0..2 {
                let d = minus(self.p[i][k], self.p[i - 1][k]);
                if laenge(d) > glied {
                    self.p[i][k] = plus(self.p[i - 1][k], einheit(d), glied);
                }
            }
        }
        self.ruecken(halt, breit);
    }

    /// Brings two points to `soll` apart (`nur_weiter`: only if they are closer); `anteil` is how
    /// much of it the second one moves.
    fn zug(&mut self, a: (usize, usize), b: (usize, usize), soll: f64, anteil: f64, fest: f64, nur_weiter: bool) {
        let (pa, pb) = (self.p[a.0][a.1], self.p[b.0][b.1]);
        let d = minus(pb, pa);
        let q = mal(d, d);
        if q < 1e-18 || nur_weiter && q >= soll * soll {
            return;
        }
        let l = q.sqrt();
        let f = (soll - l) / l * fest;
        self.p[b.0][b.1] = plus(pb, d, f * anteil);
        if a.0 > 0 {
            self.p[a.0][a.1] = plus(pa, d, -f * (1.0 - anteil));
        }
    }

    /// The cloth stays behind the back, and doesn't fly over the head.
    fn ruecken(&mut self, halt: &Halt, breit: f64) {
        for (i, reihe) in self.p.iter_mut().enumerate().skip(1) {
            let s = i as f64 / TEILE as f64 * breit * 1.6;
            for (k, p) in reihe.iter_mut().enumerate() {
                let r = minus(*p, halt.oben[k]);
                let hinten = mal(r, halt.zurueck);
                let muss = 0.08 * s;
                if hinten < muss {
                    *p = plus(*p, halt.zurueck, muss - hinten);
                }
                let tief = mal(r, halt.runter);
                if tief < 0.12 * s {
                    *p = plus(*p, halt.runter, 0.12 * s - tief);
                }
            }
        }
    }
}

/// Hanging straight down the back.
fn glatt(halt: &Halt) -> Reihen {
    let glied = laenge(minus(halt.oben[1], halt.oben[0])) * 1.6 / TEILE as f64;
    let ab = einheit(plus(halt.runter, halt.zurueck, 0.1));
    std::array::from_fn(|i| [0, 1].map(|k| plus(halt.oben[k], ab, glied * i as f64)))
}

/// Every cape in view, by its wearer.
#[derive(Default)]
pub struct Tuecher {
    alle: HashMap<u64, Tuch>,
    geputzt: Option<Instant>,
}
impl Tuecher {
    /// `fern` is how many blocks away the wearer is.
    pub fn reihen(&mut self, kennung: u64, halt: Halt, fern: f64, jetzt: Instant, wahl: &Wahl) -> Reihen {
        if self.geputzt.is_none_or(|g| jetzt.saturating_duration_since(g) > Duration::from_secs(5)) {
            self.geputzt = Some(jetzt);
            self.alle.retain(|_, t| jetzt.saturating_duration_since(t.wann) < Duration::from_secs(5));
        }
        let tuch = self.alle.entry(kennung).or_insert_with(|| Tuch::neu(halt, jetzt, kennung));
        tuch.runden = if fern < 14.0 { 10 } else if fern < 32.0 { 5 } else { 3 };
        tuch.weiter(halt, jetzt, wahl);
        if tuch.p.iter().flatten().flatten().any(|v| !v.is_finite()) {
            *tuch = Tuch::neu(halt, jetzt, kennung);
        }
        // Asked twice for one picture, it hangs from where the shoulders are now.
        let schub = [0, 1].map(|k| minus(halt.oben[k], tuch.p[0][k]));
        // Soft waves run down the cloth. They only bend it, so they can't throw it about.
        let breit = laenge(minus(halt.oben[1], halt.oben[0]));
        let schnell = (laenge([tuch.tempo[0], 0.0, tuch.tempo[2]]) / 5.6).min(1.4);
        // The setting for movement counts for the waves too, down to none at all.
        let hub = breit * wahl.schwung.min(1.8) * match wahl.wind {
            0 => 0.052 * schnell,
            1 => 0.028 + 0.052 * schnell,
            _ => 0.07 + 0.08 * schnell,
        };
        let quer = einheit(minus(halt.oben[1], halt.oben[0]));
        std::array::from_fn(|i| {
            let s = i as f64 / TEILE as f64;
            let (a, b) = (i.saturating_sub(1), (i + 1).min(TEILE));
            // Out of the cloth's own face, wherever it points there.
            let laengs = einheit(minus(tuch.p[b][0], tuch.p[a][0]));
            let mut hinaus = einheit(kreuz(quer, laengs));
            if mal(hinaus, halt.zurueck) < 0.0 {
                hinaus = plus([0.0; 3], hinaus, -1.0);
            }
            let wachse = s.powf(0.8);
            [0, 1].map(|k| {
                let p = s * 7.5 - tuch.lauf + k as f64 * 0.8;
                let welle = p.sin() + 0.35 * (p * 1.7 + 1.0).sin();
                // Never into the back.
                let weg = (welle * hub + hub * 0.6) * wachse;
                let punkt = plus(plus(tuch.p[i][k], schub[k], 1.0), hinaus, weg);
                let hinten = mal(minus(punkt, halt.oben[k]), halt.zurueck);
                plus(punkt, halt.zurueck, (0.05 * s * breit * 1.6 - hinten).max(0.0))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Runs a wearer facing -z (the cloth hangs at +z) at `tempo` for five seconds.
    fn lauf(tempo: V3, wahl: Wahl, bilder: usize) -> (Reihen, f64) {
        let mut alle = Tuecher::default();
        let start = Instant::now();
        let mut r = None;
        let mut unruhe = 0.0f64;
        for n in 0..5 * bilder {
            let t = n as f64 / bilder as f64;
            let o = plus([1000.0, 71.4, -2000.0], tempo, t);
            let halt = Halt { oben: [plus(o, [-0.3, 0.0, 0.0], 1.0), plus(o, [0.3, 0.0, 0.0], 1.0)], zurueck: [0.0, 0.0, 1.0], runter: [0.0, -1.0, 0.0] };
            let neu: Reihen = alle.reihen(7, halt, 0.0, start + Duration::from_secs_f64(t), &wahl).map(|z| z.map(|p| minus(p, o)));
            if let Some(alt) = r.replace(neu)
                && t > 3.0
            {
                unruhe = unruhe.max(laenge(minus(neu[TEILE][0], alt[TEILE][0])) * bilder as f64);
            }
        }
        (r.unwrap(), unruhe)
    }
    fn winkel(r: &Reihen) -> f64 {
        let d = minus(r[TEILE][0], r[0][0]);
        d[2].atan2(-d[1]).to_degrees()
    }
    const RUHE: Wahl = Wahl { an: true, blockig: false, wind: 0, schwere: 1.0, schwung: 1.0 };

    #[test]
    fn haengt_still_weht_im_lauf_und_bleibt_gleich_lang() {
        for bilder in [30, 60, 144, 1000] {
            let (steht, unruhe) = lauf([0.0; 3], RUHE, bilder);
            assert!((3.0..9.0).contains(&winkel(&steht)), "steht {} bei {bilder}", winkel(&steht));
            assert!(unruhe < 0.02, "unruhig {unruhe} bei {bilder}");
            let (geht, _) = lauf([0.0, 0.0, -4.3], RUHE, bilder);
            let (rennt, u) = lauf([0.0, 0.0, -5.6], RUHE, bilder);
            assert!((15.0..35.0).contains(&winkel(&geht)), "geht {}", winkel(&geht));
            assert!(winkel(&rennt) > winkel(&geht) + 2.0 && winkel(&rennt) < 45.0, "rennt {}", winkel(&rennt));
            println!("{bilder}: steht {:.1} geht {:.1} rennt {:.1} unruhe {u:.3}", winkel(&steht), winkel(&geht), winkel(&rennt));
            assert!(u < 0.6, "zittert {u} bei {bilder}");
            // The waves are to be seen: how far the middle bows out of the line from top to end.
            let bauch = |r: &Reihen| { let (o, u) = (r[0][0], r[TEILE][0]); (1..TEILE).map(|i| { let f = i as f64 / TEILE as f64; laenge(minus(r[i][0], mitte(o, u, f))) }).fold(0.0, f64::max) };
            println!("Bauch beim Rennen {:.3}", bauch(&rennt));
            for r in [steht, geht, rennt] {
                for i in 1..=TEILE {
                    let l = laenge(minus(r[i][0], r[i - 1][0]));
                    assert!((0.050..0.075).contains(&l), "{l}");
                    assert!(r[i][0][2] > 0.0, "steckt im Rücken");
                }
            }
        }
    }
    #[test]
    fn wind_seitwaerts_und_fallen_bleiben_ordentlich() {
        for wind in 0..3 {
            for tempo in [[5.6, 0.0, 0.0], [0.0, -40.0, 0.0], [0.0, 8.0, 0.0], [0.0, 0.0, 6.0], [20.0, 0.0, -20.0]] {
                let (r, _) = lauf(tempo, Wahl { wind, ..RUHE }, 60);
                for i in 1..=TEILE {
                    let w = laenge(minus(r[i][1], r[i][0]));
                    assert!((0.45..0.75).contains(&w), "wind {wind} {tempo:?}: breit {w} in Reihe {i}");
                    assert!(r[i][0][2] > 0.0);
                }
            }
        }
        let (seite, _) = lauf([5.6, 0.0, 0.0], RUHE, 60);
        println!("seitwärts {:.2}", seite[TEILE][0][0] - seite[0][0][0]);
        assert!(seite[TEILE][0][0] - seite[0][0][0] < -0.08, "schwingt nicht zur Seite");
    }
    #[test]
    fn hundert_umhaenge_sind_billig() {
        let mut alle = Tuecher::default();
        let start = Instant::now();
        for n in 0..60u64 {
            for k in 0..100 {
                let o = [k as f64, 70.0, n as f64 * -0.09];
                let halt = Halt { oben: [o, plus(o, [0.6, 0.0, 0.0], 1.0)], zurueck: [0.0, 0.0, 1.0], runter: [0.0, -1.0, 0.0] };
                alle.reihen(k, halt, 0.0, start + Duration::from_millis(n * 16), &Wahl::default());
            }
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / 60.0;
        println!("{ms:.2} ms je Bild für 100 Umhänge");
        assert!(ms < 60.0);
    }
}
#[cfg(test)]
mod huepfen {
    use super::*;
    /// Sprinting and jumping as in the game, positions in steps of a twentieth of a second.
    #[test]
    fn beim_springen_bleibt_der_umhang_ruhig() {
        let mut alle = Tuecher::default();
        let start = Instant::now();
        let (mut tief, mut hoch) = (180.0f64, 0.0f64);
        for n in 0..1200 {
            let t = n as f64 / 144.0;
            let ort = |tick: f64| {
                let s = (tick / 12.0).fract() * 0.6;
                [0.0, 70.0 + (8.4 * s - 14.0 * s * s).max(0.0), -tick * 0.28]
            };
            let tick = t * 20.0;
            let o = mitte(ort(tick.floor()), ort(tick.floor() + 1.0), tick.fract());
            let halt = Halt { oben: [plus(o, [-0.3, 0.0, 0.0], 1.0), plus(o, [0.3, 0.0, 0.0], 1.0)], zurueck: [0.0, 0.0, 1.0], runter: [0.0, -1.0, 0.0] };
            let r = alle.reihen(1, halt, 0.0, start + Duration::from_secs_f64(t), &Wahl::default());
            if t > 3.0 {
                let d = minus(r[TEILE][0], r[0][0]);
                let w = d[2].atan2(-d[1]).to_degrees();
                (tief, hoch) = (tief.min(w), hoch.max(w));
            }
        }
        println!("springend: {tief:.0} bis {hoch:.0} Grad");
        assert!(hoch < 62.0 && hoch - tief < 25.0, "{tief} {hoch}");
    }
}
#[cfg(test)]
mod mass {
    use super::*;
    /// How fast the lower edge moves against the wearer on average, in capes a second: standing,
    /// sprinting, looking about quickly, and stopping again and again.
    pub fn unruhe(wahl: &Wahl) -> [f64; 4] {
        [0, 1, 2, 3].map(|art| {
            let mut alle = Tuecher::default();
            let start = Instant::now();
            let (mut alt, mut summe, mut z) = (None, 0.0, 0.0f64);
            for n in 0..1440 {
                let t = n as f64 / 144.0;
                let dreh = if art == 2 { 0.9 * (t * 5.0).sin() } else { 0.0 };
                if art == 1 || art == 3 && t % 1.4 < 0.7 {
                    z -= 5.6 / 144.0;
                }
                let (s, c) = dreh.sin_cos();
                let (quer, hinten) = ([c, 0.0, -s], [s, 0.0, c]);
                let o = plus([0.0, 70.0, z], hinten, 0.13);
                let halt = Halt { oben: [plus(o, quer, -0.3), plus(o, quer, 0.3)], zurueck: hinten, runter: [0.0, -1.0, 0.0] };
                let r = alle.reihen(1, halt, 0.0, start + Duration::from_secs_f64(t), wahl);
                let d = minus(r[TEILE][0], halt.oben[0]);
                let d = [mal(d, quer), d[1], mal(d, hinten)];
                if let Some(a) = alt.replace(d) && t > 2.0 {
                    summe += laenge(minus(d, a)) / 0.96;
                }
            }
            summe / 8.0
        })
    }
    #[test]
    fn wackelt_nur_leicht() {
        let u = unruhe(&Wahl::default());
        println!("Unruhe: steht {:.2} rennt {:.2} dreht {:.2} stoppt {:.2}", u[0], u[1], u[2], u[3]);
        // To be seen, but calm.
        assert!((0.12..0.26).contains(&u[1]) && u[0] < 0.06 && u[2] < 0.9 && u[3] < 1.5, "{u:?}");
    }
}
