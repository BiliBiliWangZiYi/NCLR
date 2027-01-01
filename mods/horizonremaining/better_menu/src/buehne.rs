//! Die Bühne: sammelt, was in 3D zu sehen ist, und reicht es an die Grafikkarte weiter.
//!
//! Gezeichnet wird in `mixins/frueh.rs`; hier entstehen Ecken, Kamera und Licht. Ist die
//! Grafikkarte (noch) nicht so weit, malt [`Buehne::einfach`] dasselbe ohne die ganze Pracht.
use crate::compat::*;
use crate::szene::{Kamera, P3, laenge, minus, punkt};
use mod_api::DrawContext;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const BILD: &str = "better_menu:bild";
/// Zahlen je Ecke: Ort, Normale, Texturort, Rechteck im Atlas, Farbe, Stoff.
pub const JE_ECKE: usize = 20;

/// Wie eine Fläche aussieht. `glut` leuchtet selbst, `rau` geht von 0 (Spiegel) bis 1 (Wolle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stoffart {
    pub glut: f32,
    pub rau: f32,
    pub art: f32,
    pub extra: f32,
}
pub const FEST: f32 = 0.0;
pub const LOECHRIG: f32 = 1.0;
pub const FLAMME: f32 = 2.0;
pub const SCHEIN: f32 = 3.0;
/// Laub: undurchsichtig, mit dunklen Lücken.
pub const LAUB: f32 = 4.0;
pub const PORTAL: f32 = 5.0;
pub const RAUCH: f32 = 6.0;
pub const FLACH: f32 = 7.0;
/// Als `extra`: diese Fläche wirft keinen Schatten.
pub const OHNE_SCHATTEN: f32 = 2.0;

/// Rauheit und Leuchten nach dem Namen der Textur.
pub fn stoffart(name: &str, loechrig: bool) -> Stoffart {
    let n = name.rsplit('/').next().unwrap_or(name);
    let (glut, rau) = match n {
        "packed_ice" | "blue_ice" | "ice" => (0.0, 0.10),
        "snow" | "powder_snow" => (0.0, 0.62),
        "magma" => (1.6, 0.8),
        "glowstone" | "shroomlight" | "sea_lantern" => (1.25, 0.6),
        "amethyst_block" | "budding_amethyst" => (0.35, 0.22),
        "amethyst_cluster" | "large_amethyst_bud" => (0.9, 0.2),
        // Ein Cape soll man auch nachts gut sehen.
        _ if n.contains("cape_club") => (0.30, 0.9),
        _ if n.ends_with("_ore") => (0.55, 0.55),
        _ if n.contains("deepslate") => (0.0, 0.55),
        _ if n.contains("wool") => (0.0, 0.97),
        _ if n.contains("planks") || n.contains("log") || n.contains("barrel") => (0.0, 0.72),
        _ => (0.0, 0.85),
    };
    let art = if n.contains("leaves") { LAUB } else if loechrig { LOECHRIG } else { FEST };
    Stoffart { glut, rau, art, extra: 0.0 }
}

#[derive(Clone, Copy)]
pub struct Quad {
    pub p: [P3; 4],
    pub n: P3,
    pub uv: [[f32; 2]; 4],
    /// Nummer in [`Buehne::namen`]; 0 heißt ohne Textur.
    pub bild: u16,
    pub farbe: P3,
    pub alpha: f32,
    pub stoff: Stoffart,
}

#[derive(Clone, Copy)]
pub struct Lampe {
    pub ort: P3,
    pub weite: f32,
    pub farbe: P3,
}

/// Das Licht einer Szene.
#[derive(Clone)]
pub struct Licht {
    pub zeit: f32,
    /// Das Licht mit weichen Schatten in alle Richtungen: Ort, Größe, Farbe, Reichweite.
    pub feuer: (P3, f32, P3, f32),
    /// Fernes Licht: Richtung dorthin, Weichheit, Farbe, Mitte und halbe Breite des Schattens.
    pub mond: (P3, f32, P3, P3, f32),
    pub ambient: P3,
    pub ao: f32,
    pub nebel: (P3, f32),
    /// 0 Nachthimmel, 1 Höhle, 2 Schacht.
    pub himmel: f32,
    pub belichtung: f32,
    pub bloom: f32,
    pub strahlen: f32,
    /// Helligkeit am Grund des Schachts.
    pub tief: f32,
    pub lampen: Vec<Lampe>,
}
impl Licht {
    pub fn nacht(zeit: f32) -> Self {
        Self {
            zeit,
            feuer: ([0.0; 3], 0.2, [0.0; 3], 20.0),
            mond: ([-0.42, 0.62, -0.46], 0.10, [0.0; 3], [0.0; 3], 20.0),
            ambient: [0.10; 3],
            ao: 1.3,
            nebel: ([0.02, 0.03, 0.07], 0.02),
            himmel: 0.0,
            belichtung: 1.0,
            bloom: 0.55,
            strahlen: 1.0,
            tief: 0.0,
            lampen: Vec::new(),
        }
    }
}

/// Was sich nicht mehr bewegt, einmal ausgerechnet.
pub struct Vorrat {
    fest: Vec<Quad>,
    namen: Vec<String>,
    nummern: HashMap<String, u16>,
}

pub struct Buehne {
    pub k: Kamera,
    /// Kommt zu `fest` dazu, ohne jedes Bild neu gerechnet zu werden.
    vorrat: Option<Arc<Vorrat>>,
    pub fest: Vec<Quad>,
    pub durch: Vec<Quad>,
    pub namen: Vec<String>,
    nummern: HashMap<String, u16>,
}

impl Buehne {
    pub fn neu(k: Kamera) -> Self {
        Self { k, vorrat: None, fest: Vec::with_capacity(1500), durch: Vec::with_capacity(900), namen: vec![String::new()], nummern: HashMap::new() }
    }
    /// Übernimmt fertige Vierecke samt ihren Bildnummern. Geht nur auf einer leeren Bühne.
    pub fn uebernimm(&mut self, v: &Arc<Vorrat>) {
        self.vorrat = Some(Arc::clone(v));
        self.namen.clone_from(&v.namen);
        self.nummern.clone_from(&v.nummern);
    }
    pub fn vorrat(&self) -> Arc<Vorrat> {
        Arc::new(Vorrat { fest: self.fest.clone(), namen: self.namen.clone(), nummern: self.nummern.clone() })
    }
    pub fn bild(&mut self, name: &str) -> u16 {
        if name.is_empty() {
            return 0;
        }
        if let Some(n) = self.nummern.get(name) {
            return *n;
        }
        let n = self.namen.len() as u16;
        self.namen.push(name.to_owned());
        self.nummern.insert(name.to_owned(), n);
        n
    }
    /// Ein Viereck, das zum Betrachter schaut.
    pub fn tafel(&mut self, p: P3, breit: f32, hoch: f32, farbe: P3, alpha: f32, stoff: Stoffart) {
        let (s, c) = self.k.yaw.to_radians().sin_cos();
        let (sp, cp) = self.k.pitch.to_radians().sin_cos();
        let r = [c * breit / 2.0, 0.0, -s * breit / 2.0];
        // Flammen bleiben senkrecht, alles andere schaut dich genau an.
        let o = if stoff.art == FLAMME { [0.0, hoch / 2.0, 0.0] } else { [s * sp * hoch / 2.0, cp * hoch / 2.0, c * sp * hoch / 2.0] };
        let e = |a: f32, b: f32| -> P3 { std::array::from_fn(|i| p[i] + r[i] * a + o[i] * b) };
        self.durch.push(Quad {
            p: [e(-1.0, 1.0), e(1.0, 1.0), e(1.0, -1.0), e(-1.0, -1.0)],
            n: minus(self.k.ort, p),
            uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            bild: 0,
            farbe,
            alpha,
            stoff,
        });
    }
    /// Ein runder Lichtschein in der Luft.
    pub fn schein(&mut self, p: P3, r: f32, farbe: P3, kraft: f32) {
        if kraft > 0.002 {
            self.tafel(p, r * 2.0, r * 2.0, farbe, 1.0, Stoffart { glut: kraft, rau: 1.0, art: SCHEIN, extra: 0.0 });
        }
    }
    /// Ein kleiner Würfel aus Licht oder Schnee, als Quadrat zum Betrachter.
    pub fn klotz(&mut self, p: P3, g: f32, farbe: P3, alpha: f32, glut: f32) {
        if alpha > 0.01 {
            self.tafel(p, g, g, farbe, alpha, Stoffart { glut, rau: 1.0, art: FLACH, extra: 0.0 });
        }
    }
    /// Ein kleines Bild aus lauter Punkten, das zum Betrachter schaut.
    pub fn muster(&mut self, p: P3, g: f32, zeilen: &[&str], farbe: P3, alpha: f32, glut: f32) {
        let (s, c) = self.k.yaw.to_radians().sin_cos();
        let hoch = zeilen.len() as f32;
        for (j, z) in zeilen.iter().enumerate() {
            let breit = z.len() as f32;
            for (i, _) in z.char_indices().filter(|c| c.1 == '#') {
                let (a, b) = ((i as f32 + 0.5 - breit / 2.0) * g, (hoch / 2.0 - j as f32 - 0.5) * g);
                self.klotz([p[0] + c * a, p[1] + b, p[2] - s * a], g * 1.02, farbe, alpha, glut);
            }
        }
    }
    /// Ein rundlicher Baumstamm: zwei Balken, ineinander verdreht. `achse` 0 liegt quer, 2 nach hinten.
    pub fn stamm(&mut self, mitte: P3, dick: f32, lang: f32, dreh: [f32; 3], farbe: P3) {
        let l = "minecraft:block/spruce_log";
        for (i, w) in [0.0, std::f32::consts::FRAC_PI_4].into_iter().enumerate() {
            let d = dick * if i == 0 { 1.0 } else { 0.995 };
            self.quader(mitte, [d * 0.92, d * 0.92, lang / 2.0], [dreh[0], dreh[1], dreh[2] + w], [l, l, l], farbe, None);
        }
    }
    /// Ein Quader im Raum, gedreht um seine Mitte. `bilder`: oben, Seiten, unten.
    pub fn quader(&mut self, mitte: P3, halb: P3, dreh: [f32; 3], bilder: [&str; 3], farbe: P3, stoff: Option<Stoffart>) {
        let m = crate::figuren::Lage::schieben(mitte[0], mitte[1], mitte[2])
            .mal(crate::figuren::Lage::drehen(1, dreh[1]))
            .mal(crate::figuren::Lage::drehen(0, dreh[0]))
            .mal(crate::figuren::Lage::drehen(2, dreh[2]));
        let [x, y, z] = halb;
        let nr = bilder.map(|b| self.bild(b));
        let art = bilder.map(|b| stoff.unwrap_or_else(|| stoffart(b, false)));
        for (e, n, b, (u, v)) in [
            ([[-x, y, z], [x, y, z], [x, y, -z], [-x, y, -z]], [0.0, 1.0, 0.0], 0, (x, z)),
            ([[-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]], [0.0, -1.0, 0.0], 2, (x, z)),
            ([[-x, y, -z], [x, y, -z], [x, -y, -z], [-x, -y, -z]], [0.0, 0.0, -1.0], 1, (x, y)),
            ([[x, y, z], [-x, y, z], [-x, -y, z], [x, -y, z]], [0.0, 0.0, 1.0], 1, (x, y)),
            ([[-x, y, z], [-x, y, -z], [-x, -y, -z], [-x, -y, z]], [-1.0, 0.0, 0.0], 1, (z, y)),
            ([[x, y, -z], [x, y, z], [x, -y, z], [x, -y, -z]], [1.0, 0.0, 0.0], 1, (z, y)),
        ] {
            // Die Textur wird nicht gestaucht: ein halber Block zeigt ein halbes Bild.
            let (u, v) = ((u * 2.0).min(1.0), (v * 2.0).min(1.0));
            self.fest.push(Quad {
                p: e.map(|p| m.ort(p)),
                n: m.richtung(n),
                uv: [[0.0, 0.0], [u, 0.0], [u, v], [0.0, v]],
                bild: nr[b],
                farbe,
                alpha: 1.0,
                stoff: art[b],
            });
        }
    }
}

thread_local! {
    static OFFEN: RefCell<Option<Buehne>> = const { RefCell::new(None) };
}
/// Ab jetzt landet alles Räumliche auf der Bühne statt flach im Bild.
pub fn oeffne(k: Kamera) {
    OFFEN.with_borrow_mut(|b| *b = Some(Buehne::neu(k)));
}
/// Arbeitet auf der offenen Bühne; `None`, wenn keine offen ist.
pub fn mit<T>(f: impl FnOnce(&mut Buehne) -> T) -> Option<T> {
    OFFEN.with_borrow_mut(|b| b.as_mut().map(f))
}

type M4 = [[f32; 4]; 4];
#[cfg(test)]
fn mal(a: &M4, b: &M4) -> M4 {
    // Beide nach Spalten geordnet, wie die Grafikkarte sie will.
    std::array::from_fn(|s| std::array::from_fn(|z| (0..4).map(|i| a[i][z] * b[s][i]).sum()))
}
fn umgekehrt(m: &M4) -> M4 {
    let mut a: [[f64; 8]; 4] = std::array::from_fn(|z| std::array::from_fn(|s| if s < 4 { f64::from(m[s][z]) } else { f64::from(u8::from(s - 4 == z)) }));
    for i in 0..4 {
        let p = (i..4).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap_or(i);
        a.swap(i, p);
        let d = a[i][i];
        a[i].iter_mut().for_each(|v| *v /= d);
        for j in 0..4 {
            if j != i {
                let f = a[j][i];
                for s in 0..8 {
                    a[j][s] -= f * a[i][s];
                }
            }
        }
    }
    std::array::from_fn(|s| std::array::from_fn(|z| a[z][s + 4] as f32))
}
/// Aus Zeilen (rechts, oben, Tiefe, w) eine Matrix nach Spalten.
fn zeilen(z: [[f32; 4]; 4]) -> M4 {
    std::array::from_fn(|s| std::array::from_fn(|i| z[i][s]))
}
fn blick(k: &Kamera, [w, h]: [f32; 2]) -> M4 {
    let (s, c) = k.yaw.to_radians().sin_cos();
    let (sp, cp) = k.pitch.to_radians().sin_cos();
    let achse = |v: P3| [v[0], v[1], v[2], -punkt(v, k.ort)];
    let (r, o, t) = (achse([c, 0.0, -s]), achse([s * sp, cp, c * sp]), achse([s * cp, -sp, c * cp]));
    let (nah, fern) = (0.06f32, 140.0f32);
    let q = fern / (fern - nah);
    let mix = |a: f32, x: [f32; 4], b: f32| -> [f32; 4] { std::array::from_fn(|i| a * x[i] + b * t[i]) };
    let mut z = mix(0.0, r, q);
    z[3] -= q * nah;
    zeilen([
        mix(2.0 * k.brennweite / w, r, 2.0 * k.mitte[0] / w - 1.0),
        mix(2.0 * k.brennweite / h, o, 1.0 - 2.0 * k.mitte[1] / h),
        z,
        t,
    ])
}

/// Alles, was ein Bild braucht, fertig für die Grafikkarte.
pub struct Auftrag {
    /// Die Ecken von allem, was steht. Ist es dasselbe wie beim letzten Mal, liegt es schon auf der
    /// Grafikkarte.
    pub stehend: Arc<Vec<u8>>,
    /// Alle anderen Ecken; sie kommen dahinter.
    pub ecken: Vec<u8>,
    /// Vierecke, die nicht durchscheinen, und die übrigen.
    pub fest: u32,
    pub durch: u32,
    pub uniform: Vec<f32>,
    /// Sechs Blicke vom Feuer und einer vom Mond.
    pub schatten: [Vec<f32>; 7],
    pub groesse: [u32; 2],
    pub innen: [u32; 2],
    pub griff: u32,
    pub mit_feuer: bool,
    pub mit_mond: bool,
}

struct Roh {
    b: Buehne,
    l: Licht,
    gr: [f32; 2],
}
static ROH: Mutex<Option<Roh>> = Mutex::new(None);
static AUFTRAG: Mutex<Option<Auftrag>> = Mutex::new(None);
/// Hier liegen die Dinge der Grafikkarte von Bild zu Bild.
pub static ABLAGE: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
/// Die Texturen vom Laden; das fertige Spiel hat eigene.
pub static FRUEH: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
static MALER: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
static MOEGLICH: AtomicBool = AtomicBool::new(false);
static KAPUTT: AtomicBool = AtomicBool::new(false);

fn sperre<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Der Lader hinterlegt hier die Funktion, die auf der Grafikkarte zeichnet.
pub fn merke_maler(m: Box<dyn Any + Send>) {
    let mut da = sperre(&MALER);
    if da.is_none() {
        *da = Some(m);
    }
}
pub fn maler<T>(f: impl FnOnce(&(dyn Any + Send)) -> Option<T>) -> Option<T> {
    sperre(&MALER).as_deref().and_then(f)
}

/// Ob die Grafikkarte mitspielt.
pub fn moeglich() -> bool {
    MOEGLICH.load(Relaxed) && !KAPUTT.load(Relaxed)
}
/// Sagt der Eingriff ins Spiel jedes Bild; `grund` steht im Log, wenn es nicht geht.
pub fn melde_moeglich() {
    MOEGLICH.store(true, Relaxed);
}
pub fn melde_kaputt() {
    KAPUTT.store(true, Relaxed);
}

/// Schließt die Bühne und legt sie für die Grafikkarte bereit; zeichnet das Bild davon.
pub fn schliesse(draw: &mut dyn DrawContext, l: Licht) {
    let Some(b) = OFFEN.with_borrow_mut(Option::take) else { return };
    let gr = draw.size();
    let [w, h] = gr;
    if moeglich() {
        draw.fill([0.0, 0.0, w, h], 0xFF03_0509);
        let _ = draw.sprite_quad(BILD, [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], None);
        *sperre(&ROH) = Some(Roh { b, l, gr });
    } else {
        b.einfach(draw, &l);
    }
}
/// Ob ein Bild wartet.
pub fn wartet() -> bool {
    sperre(&ROH).is_some()
}

/// Wann die Grafikkarte zuletzt für das Menü gerechnet hat; `None`, wenn alles weggeräumt ist.
static ZULETZT: Mutex<Option<Instant>> = Mutex::new(None);
/// In der Welt braucht niemand das Menü. Nach einer Weile gibt es die Texturen zurück, das sind
/// bei großen Fenstern über 200 MB. `true` genau einmal: jetzt aufräumen.
pub fn ausgedient() -> bool {
    let mut z = sperre(&ZULETZT);
    let alt = z.is_some_and(|z| z.elapsed() > Duration::from_secs(10));
    if alt {
        *z = None;
        RAEUMEN.store(true, Relaxed);
    }
    alt
}
static RAEUMEN: AtomicBool = AtomicBool::new(false);
/// Fragt der Maler: nur aufräumen statt zeichnen?
pub fn soll_raeumen() -> bool {
    RAEUMEN.swap(false, Relaxed)
}

/// Ohne Bildratengrenze malt das Spiel viele hundert Bilder in der Sekunde. Mehr als der
/// Bildschirm zeigt, muss die Grafikkarte nicht rechnen, und beim Laden braucht sie das Spiel
/// selbst. `true`: dieses Bild auslassen, das vorige bleibt stehen.
pub fn zu_frueh(laedt: bool) -> bool {
    let jetzt = Instant::now();
    let mut zuletzt = sperre(&ZULETZT);
    let abstand = Duration::from_micros(if laedt { 8_000 } else { 5_900 });
    if zuletzt.is_some_and(|z| jetzt.saturating_duration_since(z) < abstand) {
        *sperre(&ROH) = None;
        return true;
    }
    *zuletzt = Some(jetzt);
    false
}

/// Macht aus der Bühne den Auftrag. `such` findet das Rechteck einer Textur im Atlas.
pub fn loese(such: &dyn Fn(&str) -> Option<[f32; 4]>, groesse: [u32; 2], griff: u32) {
    let Some(Roh { b, l, gr }) = sperre(&ROH).take() else { return };
    *sperre(&AUFTRAG) = Some(auftrag(b, &l, gr, such, groesse, griff));
}
pub fn nimm() -> Option<Auftrag> {
    sperre(&AUFTRAG).take()
}

pub fn auftrag(mut b: Buehne, l: &Licht, gr: [f32; 2], such: &dyn Fn(&str) -> Option<[f32; 4]>, groesse: [u32; 2], griff: u32) -> Auftrag {
    let auge = b.k.ort;
    let fern = |q: &Quad| laenge(minus(std::array::from_fn(|i| (q.p[0][i] + q.p[2][i]) / 2.0), auge));
    b.durch.sort_by(|a, b| fern(b).total_cmp(&fern(a)));
    let rechtecke: Vec<[f32; 4]> = b.namen.iter().map(|n| if n.is_empty() { None } else { such(n) }.unwrap_or([0.0; 4])).collect();
    let schreibe = |alle: &mut dyn Iterator<Item = &Quad>, zahl: usize| {
        let mut ecken = Vec::with_capacity(zahl * 16 * JE_ECKE);
        for q in alle {
            let rect = rechtecke[usize::from(q.bild)];
            // Fehlt die Textur, tut es eine Ersatzfarbe mit eigenem Muster.
            let farbe = if q.bild != 0 && rect[2] == 0.0 {
                let e = ersatz(&b.namen[usize::from(q.bild)]);
                std::array::from_fn(|i| q.farbe[i] * e[i])
            } else {
                q.farbe
            };
            let (n, f, s) = (q.n, farbe, q.stoff);
            for (p, uv) in q.p.into_iter().zip(q.uv) {
                let ecke: [f32; JE_ECKE] = [
                    p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1], rect[0], rect[1], rect[2], rect[3],
                    f[0], f[1], f[2], q.alpha, s.glut, s.rau, s.art, s.extra,
                ];
                ecken.extend_from_slice(ecke.map(f32::to_le_bytes).as_flattened());
            }
        }
        ecken
    };
    // Was steht, wird nur neu geschrieben, wenn der Atlas ein anderer ist.
    type Fertig = (Arc<Vorrat>, Vec<[f32; 4]>, Arc<Vec<u8>>);
    static STEHEND: Mutex<Option<Fertig>> = Mutex::new(None);
    let (steht, stehend) = b.vorrat.as_ref().map_or_else(Default::default, |v| {
        let hier = &rechtecke[..v.namen.len()];
        let mut da = sperre(&STEHEND);
        if !da.as_ref().is_some_and(|d| Arc::ptr_eq(&d.0, v) && d.1 == hier) {
            *da = Some((Arc::clone(v), hier.to_vec(), Arc::new(schreibe(&mut v.fest.iter(), v.fest.len()))));
        }
        (v.fest.len(), da.as_ref().map(|d| Arc::clone(&d.2)).unwrap_or_default())
    });
    let ecken = schreibe(&mut b.fest.iter().chain(&b.durch), b.fest.len() + b.durch.len());
    let vp = blick(&b.k, gr);
    let (fo, fg, ff, fw) = l.feuer;
    let (nah, weit) = (0.06f32, 40.0f32);
    let q = weit / (weit - nah);
    // Die sechs Seiten eines Würfelbilds: quer, hoch und Tiefe als Achsen der Welt.
    let seiten: [[P3; 3]; 6] = [
        [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
        [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
        [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
    ];
    let achse = |v: P3| [v[0], v[1], v[2], -punkt(v, fo)];
    let wuerfel = |s: usize| -> Vec<f32> {
        let [x, y, t] = seiten[s].map(achse);
        let mut z = t.map(|v| v * q);
        z[3] -= q * nah;
        zeilen([x, y, z, t]).concat()
    };
    let (md, mweich, mf, mm, mb) = l.mond;
    let ml = laenge(md).max(1e-6);
    let md = md.map(|v| v / ml);
    let kreuz = |a: P3, b: P3| -> P3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] };
    let eins = |v: P3| -> P3 { let l = laenge(v).max(1e-6); v.map(|c| c / l) };
    let mx = eins(kreuz(if md[1].abs() > 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }, md));
    let my = kreuz(md, mx);
    let reihe = |v: P3, f: f32, plus: f32| [v[0] * f, v[1] * f, v[2] * f, -punkt(v, mm) * f + plus];
    let tief = 60.0;
    let mvp = zeilen([reihe(mx, 1.0 / mb, 0.0), reihe(my, 1.0 / mb, 0.0), reihe(md, -0.5 / tief, 0.5), [0.0, 0.0, 0.0, 1.0]]);

    // Größer rechnen als zeigen, soweit es die Grafikkarte schafft: das glättet die Kanten.
    let punkte = (groesse[0] * groesse[1]).max(1) as f32;
    let mehr = crate::wahl::feinheit(punkte);
    let innen = groesse.map(|g| ((g as f32 * mehr).round() as u32).max(1));
    let (iw, ih) = (innen[0] as f32, innen[1] as f32);
    let mut un: Vec<f32> = Vec::with_capacity(216);
    un.extend(vp.concat());
    un.extend(umgekehrt(&vp).concat());
    un.extend(mvp.concat());
    un.extend([auge[0], auge[1], auge[2], l.zeit % 3600.0, iw, ih, 1.0 / iw, 1.0 / ih]);
    un.extend([fo[0], fo[1], fo[2], fg, ff[0], ff[1], ff[2], fw]);
    un.extend([md[0], md[1], md[2], mweich, mf[0], mf[1], mf[2], mb]);
    un.extend([l.ambient[0], l.ambient[1], l.ambient[2], l.ao, l.nebel.0[0], l.nebel.0[1], l.nebel.0[2], l.nebel.1]);
    un.extend([l.himmel, l.belichtung, l.bloom, l.strahlen]);
    let zahl = l.lampen.len().min(15);
    // An dritter Stelle: wie groß ein Block in einem Block Abstand ist, gemessen an der Bildhöhe.
    un.extend([0.0, zahl as f32, b.k.brennweite / gr[1], l.tief]);
    for p in l.lampen.iter().take(zahl) {
        un.extend([p.ort[0], p.ort[1], p.ort[2], p.weite, p.farbe[0], p.farbe[1], p.farbe[2], 0.0]);
    }
    un.resize(216, 0.0);
    un[212] = groesse[0] as f32;
    un[213] = groesse[1] as f32;
    let da = |f: P3| f.iter().any(|v| *v > 0.0);
    Auftrag {
        fest: (steht + b.fest.len()) as u32,
        durch: b.durch.len() as u32,
        stehend,
        ecken,
        uniform: un,
        schatten: std::array::from_fn(|i| if i < 6 { wuerfel(i) } else { mvp.concat() }),
        groesse,
        innen,
        griff,
        mit_feuer: da(ff),
        mit_mond: da(mf),
    }
}
/// Nummer der Zahl im Auftrag, die sagt, ob der Atlas schon linear gelesen wird.
pub const ATLAS_SRGB: usize = 84;

/// Farbe für eine Textur, die es (noch) nicht gibt.
pub fn ersatz(name: &str) -> P3 {
    let c = |v: u32| [16, 8, 0].map(|s| (v >> s & 255) as f32 / 255.0);
    let n = name.rsplit('/').next().unwrap_or(name);
    c(match n {
        "snow" => 0xEFF6FA,
        "grass_block_snow" => 0xC8CDD2,
        "packed_ice" => 0x8DB4FA,
        "blue_ice" => 0x74A8FD,
        "spruce_log" => 0x3A2510,
        "stripped_spruce_log" | "spruce_planks" => 0x72553A,
        "dark_oak_planks" => 0x432B14,
        "spruce_leaves" => 0x9AA89A,
        "magma" => 0xD06020,
        "red_wool" => 0xA12722,
        "white_wool" => 0xE9ECEC,
        "brown_wool" => 0x724728,
        "orange_wool" => 0xF07613,
        "yellow_wool" => 0xF8C527,
        "light_blue_wool" => 0x3AAFD9,
        "glowstone" => 0xFFD98A,
        "dirt" | "barrel_top" | "barrel_side" => 0x86643B,
        "deepslate" | "polished_deepslate" | "deepslate_tiles" | "deepslate_bricks" => 0x4A4A50,
        "amethyst_block" | "budding_amethyst" | "amethyst_cluster" => 0x8F67C8,
        "stone" | "cobblestone" | "mossy_cobblestone" => 0x7F7F7F,
        _ => 0x8A8A8A,
    })
}

impl Buehne {
    /// Der Ersatz ohne eigenen Renderer: von hinten nach vorne, mit schlichtem Licht.
    fn einfach(mut self, draw: &mut dyn DrawContext, l: &Licht) {
        let [w, h] = draw.size();
        let ton = |p: P3, a: f32| {
            let v = |i: usize| ((1.0 - (-1.3 * p[i]).exp()).clamp(0.0, 1.0).powf(0.7) * 255.0) as u32;
            ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24 | v(0) << 16 | v(1) << 8 | v(2)
        };
        let n = l.nebel.0;
        draw.fill_gradient([0.0, 0.0, w, h], ton(n.map(|v| v * 1.2), 1.0), ton(n.map(|v| v * 3.0), 1.0));
        let auge = self.k.ort;
        let mitte = |q: &Quad| -> P3 { std::array::from_fn(|i| q.p.iter().map(|p| p[i]).sum::<f32>() / 4.0) };
        if let Some(v) = &self.vorrat {
            self.fest.extend_from_slice(&v.fest);
        }
        self.fest.retain(|q| punkt(minus(auge, mitte(q)), q.n) > 0.0);
        self.fest.append(&mut self.durch);
        self.fest.sort_by(|a, b| laenge(minus(mitte(b), auge)).total_cmp(&laenge(minus(mitte(a), auge))));
        for q in &self.fest {
            let mut e = [[0.0; 2]; 4];
            if !e.iter_mut().zip(q.p).all(|(e, p)| self.k.bild(p).map(|b| *e = b.0).is_some()) {
                continue;
            }
            let m = mitte(q);
            if q.stoff.art >= FLAMME {
                let f: P3 = q.farbe.map(|v| v * q.stoff.glut.min(2.0));
                if q.stoff.art != SCHEIN && q.stoff.art != RAUCH {
                    draw.quad(e, ton(f, q.alpha * 0.8));
                }
                continue;
            }
            let nl = laenge(q.n).max(1e-6);
            let mut s: P3 = l.ambient.map(|v| v * 2.0 + q.stoff.glut);
            for (ort, f) in l.lampen.iter().map(|p| (p.ort, p.farbe)).chain([(l.feuer.0, l.feuer.2)]) {
                let d = minus(ort, m);
                let r = laenge(d).max(0.3);
                let k = (0.25 + 0.75 * (punkt(d, q.n) / r / nl).max(0.0)) / (0.6 + r * r) * 0.35;
                s = std::array::from_fn(|i| s[i] + f[i] * k);
            }
            let f: P3 = std::array::from_fn(|i| s[i] * q.farbe[i]);
            let name = &self.namen[usize::from(q.bild)];
            if name.is_empty() || !draw.sprite_quad(name, e, q.uv, Some(ton(f, 1.0))) {
                let g = if name.is_empty() { [1.0; 3] } else { ersatz(name) };
                draw.quad(e, ton(std::array::from_fn(|i| f[i] * g[i]), 1.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k() -> Kamera {
        Kamera { ort: [1.0, 2.0, -7.0], yaw: 12.0, pitch: 9.0, brennweite: 450.0, mitte: [470.0, 160.0] }
    }

    #[test]
    fn die_matrix_zeigt_dasselbe_wie_die_kamera() {
        let (k, gr) = (k(), [860.0, 342.0]);
        let (m, i) = (blick(&k, gr), umgekehrt(&blick(&k, gr)));
        let an = |m: &M4, p: [f32; 4]| -> [f32; 4] { std::array::from_fn(|z| (0..4).map(|s| m[s][z] * p[s]).sum()) };
        for p in [[0.0, 0.5, 0.4], [3.0, 1.0, 5.0], [-4.0, 3.0, 12.0]] {
            let q = an(&m, [p[0], p[1], p[2], 1.0]);
            let b = k.bild(p).unwrap().0;
            let x = [(q[0] / q[3] + 1.0) / 2.0 * gr[0], (1.0 - q[1] / q[3]) / 2.0 * gr[1]];
            assert!((x[0] - b[0]).abs() < 0.05 && (x[1] - b[1]).abs() < 0.05, "{x:?} {b:?}");
            assert!((0.0..1.0).contains(&(q[2] / q[3])));
            let z = an(&i, q.map(|v| v / q[3]));
            assert!((0..3).all(|j| (z[j] / z[3] - p[j]).abs() < 0.02), "{z:?} {p:?}");
        }
        let eins = mal(&m, &i);
        assert!((0..4).all(|a| (0..4).all(|b| (eins[a][b] - f32::from(u8::from(a == b))).abs() < 1e-2)));
    }

    #[test]
    fn der_auftrag_hat_die_versprochene_form() {
        let mut b = Buehne::neu(k());
        b.quader([0.0; 3], [0.5; 3], [0.1, 0.2, 0.0], ["minecraft:block/snow"; 3], [1.0; 3], None);
        b.schein([0.0, 1.0, 0.0], 1.0, [1.0; 3], 1.0);
        let mut l = Licht::nacht(1.0);
        l.lampen = vec![Lampe { ort: [0.0; 3], weite: 4.0, farbe: [1.0; 3] }; 20];
        let a = auftrag(b, &l, [860.0, 342.0], &|_| Some([0.1, 0.1, 0.2, 0.2]), [1720, 684], 7);
        assert_eq!((a.fest, a.durch), (6, 1));
        assert_eq!(a.ecken.len(), 7 * 16 * JE_ECKE);
        assert_eq!(a.uniform.len() * 4, 864);
        assert_eq!(&a.uniform[212..214], &[1720.0, 684.0]);
        assert_eq!(a.uniform[ATLAS_SRGB + 1], 15.0);
        assert!(a.schatten.iter().all(|s| s.len() == 16) && !a.mit_feuer);
    }
}
