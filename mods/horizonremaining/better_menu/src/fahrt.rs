//! Die Reise: Serverliste und Ping, die Ankunft in der Welt und das einfache Bild beim Start.
use crate::sprache::t as tr;
use crate::compat::*;
use crate::szene::*;
use crate::{Zustand, argb, himmel, lichtkreis, rgb};
use mod_api::{DrawContext, GuiVertex};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Instant;

/// Was ein Server geantwortet hat.
pub struct Antwort {
    /// Die Beschreibung als reiner Text, und so, wie der Server sie schickt: mit Farben und Bildern.
    pub motd: String,
    pub json: String,
    pub spieler: Option<(i64, i64)>,
    pub ms: u32,
    /// Das Serverbild als PNG.
    pub png: Option<Vec<u8>>,
}

/// Wege ins Spiel, die eine Mod sonst nicht hat: Serverliste, Ping und PNG-Bilder.
#[derive(Clone, Copy)]
pub struct Bruecke {
    /// Name, Adresse und gespeichertes Bild jedes Servers.
    pub liste: fn() -> Vec<(String, String, Option<Vec<u8>>)>,
    pub ping: fn(&str) -> Option<Antwort>,
    /// Breite, Höhe und RGBA.
    pub bild: fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>,
    /// Der Name des Kontos, mit dem das Spiel gestartet wurde.
    pub startkonto: fn() -> Option<String>,
    /// Der Name des Kontos, das gerade gilt.
    pub konto: fn() -> Option<String>,
    /// Der Skin des angemeldeten Kontos als PNG, und ob er schmale Arme hat.
    pub konto_skin: fn() -> Option<(Vec<u8>, bool)>,
    /// Richtig geschriebener Name, PNG und schmale Arme eines anderen Spielers.
    pub name_skin: fn(&str) -> Option<(String, Vec<u8>, bool)>,
    /// Macht aus einer Skin-Datei die 64 mal 64 Pixel, wie das Spiel sie zeichnet.
    pub haut: fn(&[u8]) -> Option<Vec<u8>>,
    /// Gibt den Skin an Mojang: ab dann trägt ihn das Konto.
    pub hochladen: fn(&[u8], bool) -> Result<(), String>,
}
static BRUECKE: OnceLock<Bruecke> = OnceLock::new();

pub fn verbinde(b: Bruecke) {
    let _ = BRUECKE.set(b);
}
pub fn bruecke() -> Option<Bruecke> {
    BRUECKE.get().copied()
}
pub fn verbunden() -> bool {
    BRUECKE.get().is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stand {
    Fragt,
    Da { motd: String, json: String, spieler: Option<(i64, i64)>, ms: u32 },
    Weg,
}
const BILD: usize = 32;
#[derive(Clone)]
pub struct Server {
    pub name: String,
    pub adresse: String,
    /// Waagrechte Streifen gleicher Farbe: Spalte von, bis, Zeile, Farbe.
    pub bild: Option<std::sync::Arc<Vec<(u8, u8, u8, u32)>>>,
    pub stand: Stand,
}
/// Die Liste und ihre Nummer; Antworten auf eine ältere Liste zählen nicht mehr.
static LISTE: LazyLock<Mutex<(u32, Arc<Vec<Server>>)>> = LazyLock::new(Default::default);

fn streifen(b: &Bruecke, png: &[u8]) -> Option<std::sync::Arc<Vec<(u8, u8, u8, u32)>>> {
    // Erst die Größe aus dem Kopf der Datei lesen, damit kein Server mit einem Riesenbild stört.
    let zahl = |i: usize| Some(u32::from_be_bytes(png.get(i..i + 4)?.try_into().ok()?));
    if zahl(16)? > 1024 || zahl(20)? > 1024 {
        return None;
    }
    let (w, h, rgba) = (b.bild)(png)?;
    let (w, h) = (w as usize, h as usize);
    if w < BILD || h < BILD || rgba.len() < w * h * 4 {
        return None;
    }
    let farbe = |x: usize, y: usize| -> u32 {
        // Mittel über die Pixel, die in dieses Feld fallen; durchsichtige zählen als Papier.
        let (x0, x1, y0, y1) = (x * w / BILD, (x + 1) * w / BILD, y * h / BILD, (y + 1) * h / BILD);
        let mut s = [0u32; 3];
        let mut n = 0;
        for yy in y0..y1 {
            for xx in x0..x1 {
                let p = &rgba[(yy * w + xx) * 4..][..4];
                let a = u32::from(p[3]);
                for (i, papier) in [0xFFu32, 0xE2, 0xB0].into_iter().enumerate() {
                    s[i] += (u32::from(p[i]) * a + papier * (255 - a)) / 255;
                }
                n += 1;
            }
        }
        // Leicht gerundet, damit sich mehr Felder zu einem Streifen verbinden.
        s.iter().fold(0xFF, |f, c| f << 8 | ((c / n + 4) & 0xF8).min(255))
    };
    let mut alle = Vec::new();
    for y in 0..BILD {
        let mut x = 0;
        while x < BILD {
            let f = farbe(x, y);
            let mut bis = x + 1;
            while bis < BILD && farbe(bis, y) == f {
                bis += 1;
            }
            alle.push((x as u8, bis as u8, y as u8, f));
            x = bis;
        }
    }
    Some(std::sync::Arc::new(alle))
}

/// Liest die Serverliste neu und fragt jeden Server im Hintergrund nach seinem Stand.
pub fn lade() {
    let Some(b) = BRUECKE.get().copied() else { return };
    let mut l = LISTE.lock().unwrap_or_else(PoisonError::into_inner);
    l.0 += 1;
    let nr = l.0;
    let neu: Vec<Server> = (b.liste)()
        .into_iter()
        .map(|(name, adresse, png)| Server { name, adresse, bild: png.and_then(|p| streifen(&b, &p)), stand: Stand::Fragt })
        .collect();
    l.1 = Arc::new(neu);
    for (i, s) in l.1.iter().enumerate() {
        let adresse = s.adresse.clone();
        let _ = std::thread::Builder::new().name("better-menu-ping".into()).spawn(move || {
            let antwort = (b.ping)(&adresse);
            let bild = antwort.as_ref().and_then(|a| streifen(&b, a.png.as_deref()?));
            let mut l = LISTE.lock().unwrap_or_else(PoisonError::into_inner);
            if l.0 != nr {
                return;
            }
            if let Some(s) = Arc::make_mut(&mut l.1).get_mut(i) {
                s.stand = antwort.map_or(Stand::Weg, |a| Stand::Da { motd: a.motd, json: a.json, spieler: a.spieler, ms: a.ms });
                s.bild = bild.or(s.bild.take());
            }
        });
    }
}

pub fn server() -> Arc<Vec<Server>> {
    LISTE.lock().unwrap_or_else(PoisonError::into_inner).1.clone()
}

/// Kürzt einen Text auf eine Breite.
pub fn kurz(draw: &dyn DrawContext, text: &str, breit: f32) -> String {
    if draw.text_width(text) <= breit {
        return text.to_owned();
    }
    let mut t: String = text.to_owned();
    while t.pop().is_some() {
        let v = format!("{}…", t.trim_end());
        if draw.text_width(&v) <= breit {
            return v;
        }
    }
    String::new()
}

pub fn mittig(draw: &mut dyn DrawContext, text: &str, x: f32, y: f32, farbe: u32) {
    let b = draw.text_width(text);
    draw.text(text, [(x - b / 2.0).round(), y.round()], farbe, true);
}

/// Ein flacher Knopf im Stil des Lagers.
pub use crate::glas::knopf;

fn flocken(draw: &mut dyn DrawContext, [w, h]: [f32; 2], zeit: f32) {
    for i in 0..110u32 {
        let r = |n: u32| zufall(i * 4 + n + 9100);
        let nah = 0.4 + r(0);
        let y = (r(1) * h + zeit * 16.0 * nah).rem_euclid(h + 4.0) - 2.0;
        let x = (r(2) * w + (zeit * 0.6 + r(3) * 9.0).sin() * 8.0 * nah).rem_euclid(w);
        draw.fill([x, y, nah * 1.3, nah * 1.3], argb([0.9, 0.94, 1.0], 0.30 + 0.35 * nah));
    }
}

/// Was der Verbindungsbildschirm des Spiels gerade weiß.
pub struct Reise<'a> {
    /// Noch keine Figur in einer Welt: hier fängt eine Reise an.
    pub neu: bool,
    pub server: bool,
    pub beigetreten: bool,
    pub status: &'a str,
    /// Fortschritt des Spiels, wenn es einen kennt (Einzelspieler).
    pub anteil: Option<f32>,
    /// Der Abbrechen-Knopf des Spiels; er wird an derselben Stelle gezeichnet.
    pub abbrechen: Option<[f32; 4]>,
    pub maus: [f32; 2],
}

/// Zeichnet statt des Verbindungsbildschirms den Sturz durch den Schacht. `false`: lieber das Original.
pub fn reise(draw: &mut dyn DrawContext, r: &Reise<'_>) -> bool {
    let mut z = crate::lager();
    let jetzt = Instant::now();
    z.zeichne_reise(draw, r, jetzt)
}

impl Zustand {
    /// Ob gerade eine Ankunft läuft, und wie lange schon. Sie beginnt, sobald die Welt da ist.
    /// `figur_da` heißt, dass das Spiel den Skin schon geladen hat.
    pub fn ankunft(&mut self, jetzt: Instant, figur_da: bool) -> Option<f32> {
        self.takte(jetzt);
        // Wurde der Flug in diesem Bild noch gezeichnet, ist die Welt noch nicht zu sehen.
        if std::mem::take(&mut self.reise_im_bild) {
            return None;
        }
        if let Some((_, zuletzt)) = self.reise.take()
            && jetzt.saturating_duration_since(zuletzt).as_secs_f32() < LANGE
        {
            self.angekommen = Some(jetzt);
            self.wartet = Some((jetzt, 0.0, 0));
        }
        // Direkt nach dem Beitreten hakt das Spiel (Shader, Texturen, Chunks). Die Szene beginnt
        // erst, wenn ein paar Bilder glatt liefen, sonst verpasst man, wie die Figur entsteht.
        if let Some((vorher, summe, ruhig)) = self.wartet {
            let dt = jetzt.saturating_duration_since(vorher).as_secs_f32();
            let ruhig = if dt < 0.045 { ruhig + 1 } else { 0 };
            let summe = summe + dt.min(0.1);
            if ruhig >= 6 && figur_da || summe > 1.6 {
                self.wartet = None;
            } else {
                self.wartet = Some((jetzt, summe, ruhig));
            }
            self.angekommen = Some(jetzt);
            return Some(0.0);
        }
        let t = jetzt.saturating_duration_since(self.angekommen?).as_secs_f32();
        if t > ANKUNFT {
            self.angekommen = None;
            return None;
        }
        Some(t)
    }

    /// Läuft in der Welt gerade eine Szene? Seit wann, und ob es das Verlassen ist.
    pub fn szene_in_der_welt(&mut self) -> Option<(f32, bool)> {
        if crate::wahl::aus() {
            return None;
        }
        self.takte(Instant::now());
        if let Some((seit, _)) = self.verlaesst {
            return Some((seit.elapsed().as_secs_f32(), true));
        }
        let t = self.angekommen?.elapsed().as_secs_f32();
        (t < WECHSEL).then_some((t, false))
    }
    /// Solange die Figur entsteht, soll ihr Körper dorthin zeigen, wohin der Spieler schaut. Nach
    /// dem Beitreten steht er sonst noch nach Süden.
    pub fn richtet_aus(&self) -> bool {
        !crate::wahl::aus() && (self.wartet.is_some() || self.angekommen.is_some_and(|t| t.elapsed().as_secs_f32() < crate::wuerfel::AUFBAU))
    }
    /// Ob gerade eine Welt lädt oder man eben angekommen ist.
    pub fn laedt(&self, jetzt: Instant) -> bool {
        self.wartet.is_some() || self.angekommen.is_some() || self.reise.is_some_and(|r| jetzt.saturating_duration_since(r.1).as_secs_f32() < LANGE)
    }
    /// Hakt das Spiel, bleiben die Szenen stehen, statt ein Stück zu überspringen.
    pub fn takte(&mut self, jetzt: Instant) {
        let dt = jetzt.saturating_duration_since(self.takt);
        self.takt = jetzt;
        let Some(zu_viel) = dt.checked_sub(std::time::Duration::from_millis(100)) else { return };
        let schieb = |t: &mut Instant| *t = (*t + zu_viel).min(jetzt);
        if let Some(t) = &mut self.angekommen {
            schieb(t);
        }
        if let Some((t, _)) = &mut self.verlaesst {
            schieb(t);
        }
        if let Some((t, _)) = &mut self.reise {
            schieb(t);
        }
    }
    fn balken(draw: &mut dyn DrawContext, da: f32) {
        let [w, h] = draw.size();
        let b = (h * 0.09 * da).round();
        draw.fill([0.0, 0.0, w, b], 0xFF04_060C);
        draw.fill([0.0, h - b, w, b], 0xFF04_060C);
    }

    /// Es wird hell, und unten steht kurz, wo man ist.
    pub fn zeichne_ankunft(&self, draw: &mut dyn DrawContext, t: f32) {
        let [w, h] = draw.size();
        Self::balken(draw, 1.0 - weich((t - 2.5) / 0.6));
        draw.fill([0.0, 0.0, w, h], argb(rgb(0xF4FAFF), 1.0 - weich((t - 0.05) / 0.55)));
        if self.wartet.is_some() {
            let t = tr("Gleich da ...", "Almost there ...");
            draw.text(t, [((w - draw.text_width(t)) / 2.0).round(), (h * 0.80).round()], argb(rgb(0x7C93AE), 1.0), false);
        }
        let da = weich((t - 0.7) / 0.4) * (1.0 - weich((t - 2.3) / 0.4));
        if da > 0.02 {
            let name = self.zielname.clone().unwrap_or_else(|| tr("Willkommen zurück", "Welcome back").to_owned());
            let name = kurz(draw, &name, w * 0.42);
            let b = draw.text_width(&name) * 2.0;
            let (x, y) = (((w - b) / 2.0).round(), (h * 0.80).round());
            draw.text_scaled(&name, [x, y], argb([1.0; 3], da), true, 2.0);
        }
    }

    /// Beim Verlassen wird es dunkel, sobald der letzte Würfel weg ist.
    pub fn zeichne_abschied(&self, draw: &mut dyn DrawContext, t: f32) {
        let [w, h] = draw.size();
        Self::balken(draw, weich(t / 0.3));
        draw.fill([0.0, 0.0, w, h], argb([0.02, 0.03, 0.06], weich((t - 1.38) / 0.40)));
    }
}

/// Aus dem Pausenmenü: beginnt den Abschied. `false`, wenn das Spiel wie sonst sofort trennen soll.
pub fn verlassen_beginnt() -> bool {
    let mut z = crate::lager();
    if crate::wahl::aus() || z.verlaesst.is_some() {
        return false;
    }
    z.angekommen = None;
    z.wartet = None;
    z.verlaesst = Some((Instant::now(), false));
    true
}
/// So lange dauert der Abschied, dann trennt das Spiel.
pub const VERLASSEN: f32 = 1.85;

/// Wann der Blick von außen wieder zum eigenen Auge wechselt.
pub const WECHSEL: f32 = 3.0;

/// So lange dauert die Ankunft.
pub const ANKUNFT: f32 = 3.3;
/// Manche Server laden beim Beitreten noch ein Ressourcenpaket; so lange wartet die Ankunft.
pub const LANGE: f32 = 40.0;

/// Das allererste Bild in 3D; das Bild selbst kommt von der Grafikkarte, hier nur die Balken davor.
pub fn fruehstart(w: f32, h: f32, anteil: f32) -> Vec<([[f32; 2]; 4], u32)> {
    let mut s = Sammler { gr: [w, h], q: Vec::new() };
    crate::lager().zeichne_frueh(&mut s, Instant::now());
    // Das erste Viereck wäre der dunkle Grund unter dem Bild, das hier schon darunter liegt.
    s.q.remove(0);
    let b = (w * 0.24).clamp(90.0, 200.0);
    let (x, y) = ((w - b) / 2.0, h - 22.0);
    s.fill([x, y, b, 1.0], 0x60B0_C4E0);
    s.fill([x, y, b * anteil.clamp(0.0, 1.0), 1.0], 0xFFFF_FFFF);
    s.q
}

/// Das allererste Bild, während das Spiel noch lädt: nur einfarbige Vierecke, denn mehr kann das
/// Spiel dann noch nicht. `anteil` ist der Ladefortschritt.
pub fn fruehbild(w: f32, h: f32, anteil: f32) -> Vec<([[f32; 2]; 4], u32)> {
    static BEGINN: OnceLock<Instant> = OnceLock::new();
    let zeit = BEGINN.get_or_init(Instant::now).elapsed().as_secs_f32();
    fruehbild_bei(w, h, anteil, zeit)
}

pub fn fruehbild_bei(w: f32, h: f32, anteil: f32, zeit: f32) -> Vec<([[f32; 2]; 4], u32)> {
    let mut s = Sammler { gr: [w, h], q: Vec::new() };
    let k = Kamera { yaw: 32.0, ..ruhe([w, h], 0.0, [0.0; 2]) };
    let gr = [w, h];
    himmel(&mut s, gr, &k, zeit, h * 0.72);
    // Verschneite Hügel und Wipfel.
    for (farbe, y, a, f) in [(0x24345E, 0.72, 0.035, 0.006), (0x35477A, 0.80, 0.03, 0.009), (0x4A5E92, 0.89, 0.025, 0.012)] {
        let hoch = |x: f32| h * (y + a * (x * f + y * 40.0).sin() + a * 0.5 * (x * f * 2.7).sin());
        let n = 40;
        for i in 0..n {
            let (x0, x1) = (w * i as f32 / n as f32, w * (i + 1) as f32 / n as f32);
            s.q.push(([[x0, hoch(x0)], [x1, hoch(x1)], [x1, h], [x0, h]], argb(rgb(farbe), 1.0)));
        }
    }
    flocken(&mut s, gr, zeit);
    // Eine Laterne geht auf, während geladen wird.
    let (x, y) = (w / 2.0, h * 0.46 + (zeit * 1.2).sin() * 3.0);
    lichtkreis(&mut s, [x, y], 70.0, rgb(0xFFB050), 0.25 + 0.35 * anteil);
    let g = 13.0;
    for (r, f) in [
        ([x - g, y - g * 1.15, g * 2.0, g * 2.3], 0xFFE8_A860),
        ([x - g * 0.72, y - g * 0.95, g * 1.44, g * 1.9], 0xFFFF_D890),
        ([x - g * 0.38, y - g * 0.55, g * 0.76, g * 1.2], 0xFFFF_F2C8),
        ([x - g * 1.15, y - g * 1.4, g * 2.3, g * 0.3], 0xFF4A_2E1A),
        ([x - g * 1.15, y + g * 1.12, g * 2.3, g * 0.3], 0xFF4A_2E1A),
        ([x - 1.5, y - g * 1.75, 3.0, g * 0.36], 0xFFFF_CE50),
    ] {
        s.fill(r, f);
    }
    let b = (w * 0.3).clamp(90.0, 220.0);
    let (bx, by) = ((w - b) / 2.0, h * 0.46 + 44.0);
    s.fill([bx, by, b, 2.0], 0x90A0_B4D0);
    s.fill([bx, by, b * anteil.clamp(0.0, 1.0), 2.0], 0xFFFF_C46A);
    s.q
}

/// Sammelt einfache Formen als Vierecke, wo noch kein richtiges Zeichenwerkzeug da ist.
struct Sammler {
    gr: [f32; 2],
    q: Vec<([[f32; 2]; 4], u32)>,
}
impl Sammler {
    fn dreieck(&mut self, a: GuiVertex, b: GuiVertex, c: GuiVertex) {
        let m = |i: u32| (a.argb >> i & 255) / 3 + (b.argb >> i & 255) / 3 + (c.argb >> i & 255) / 3;
        let f = m(24) << 24 | m(16) << 16 | m(8) << 8 | m(0);
        if f >> 24 > 1 {
            self.q.push(([a.pos, b.pos, c.pos, c.pos], f));
        }
    }
}
impl DrawContext for Sammler {
    fn size(&self) -> [f32; 2] {
        self.gr
    }
    fn fill(&mut self, [x, y, w, h]: [f32; 4], argb: u32) {
        self.q.push(([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], argb));
    }
    fn fill_gradient(&mut self, [x, y, w, h]: [f32; 4], oben: u32, unten: u32) {
        const N: u32 = 28;
        let m = |i: u32, s: u32| {
            let (a, b) = ((oben >> s & 255) as f32, (unten >> s & 255) as f32);
            ((a + (b - a) * (i as f32 + 0.5) / N as f32).round() as u32) << s
        };
        for i in 0..N {
            let hh = h / N as f32;
            self.fill([x, y + hh * i as f32, w, hh + 0.05], m(i, 24) | m(i, 16) | m(i, 8) | m(i, 0));
        }
    }
    fn quad(&mut self, p: [[f32; 2]; 4], argb: u32) {
        self.q.push((p, argb));
    }
    fn triangles(&mut self, d: &[[GuiVertex; 3]]) {
        // Weiche Übergänge werden in kleine einfarbige Stücke geteilt.
        let halb = |a: GuiVertex, b: GuiVertex| {
            let m = |s: u32| ((a.argb >> s & 255) + (b.argb >> s & 255)) / 2 << s;
            GuiVertex { pos: [(a.pos[0] + b.pos[0]) / 2.0, (a.pos[1] + b.pos[1]) / 2.0], argb: m(24) | m(16) | m(8) | m(0) }
        };
        for &[a, b, c] in d {
            if a.argb == b.argb && b.argb == c.argb {
                self.dreieck(a, b, c);
                continue;
            }
            let mut offen = vec![([a, b, c], 0)];
            while let Some(([a, b, c], t)) = offen.pop() {
                if t == 3 {
                    self.dreieck(a, b, c);
                } else {
                    let (x, y, z) = (halb(a, b), halb(b, c), halb(c, a));
                    offen.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]].map(|d| (d, t + 1)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::CursorShape;

    #[test]
    fn das_fruehe_bild_ist_nicht_zu_schwer() {
        let q = fruehbild_bei(860.0, 342.0, 0.5, 1.0);
        assert!((500..60000).contains(&q.len()), "{}", q.len());
        assert!(q.iter().flat_map(|q| q.0).flatten().all(f32::is_finite));
    }

    struct Nichts;
    impl DrawContext for Nichts {
        fn size(&self) -> [f32; 2] {
            [640.0, 360.0]
        }
        fn fill(&mut self, _: [f32; 4], _: u32) {}
        fn fill_gradient(&mut self, _: [f32; 4], _: u32, _: u32) {}
        fn quad(&mut self, _: [[f32; 2]; 4], _: u32) {}
        fn triangles(&mut self, _: &[[GuiVertex; 3]]) {}
        fn text(&mut self, _: &str, _: [f32; 2], _: u32, _: bool) {}
        fn text_scaled(&mut self, _: &str, _: [f32; 2], _: u32, _: bool, _: f32) {}
        fn text_width(&self, t: &str) -> f32 {
            t.chars().count() as f32 * 6.0
        }
        fn request_cursor(&mut self, _: CursorShape) {}
        fn player_profile(&mut self, _: &mod_api::GuiPlayerProfile, _: mod_api::GuiEntityView) -> Result<(), mod_api::GuiPlayerProfileError> {
            Ok(())
        }
    }

    /// Klick auf „Beitreten“, Sturz, Beitritt, Ankunft; danach ist alles wieder offen.
    #[test]
    fn eine_reise_vom_tor_bis_in_die_welt() {
        use std::time::Duration;
        verbinde(Bruecke {
            liste: || vec![("Testserver".to_owned(), "a.example".to_owned(), None)],
            ping: |_| None,
            bild: |_| None,
            startkonto: || None,
            konto: || None,
            konto_skin: || None,
            name_skin: |_| None,
            haut: |_| None,
            hochladen: |_, _| Ok(()),
        });
        let t0 = Instant::now();
        let bei = |s: f32| t0 + Duration::from_secs_f32(s);
        let mut z = Zustand::neu(t0);
        z.gehe(crate::Seite::Himmel, t0);
        for i in 0..30 {
            z.zeichne_server(&mut Nichts, [0.0; 2], bei(i as f32 * 0.1));
        }
        let r = z.treffer.iter().find(|t| t.1 == crate::welten::Ziel::Beitreten).unwrap().0;
        z.klick_irgendwo(&|_, _, _, _| {}, [r[0] + r[2] / 2.0, r[1] + 5.0], bei(3.0));
        assert!(z.ziel.is_some());
        // Bleibt der Beitritt aus, kann man wieder wählen.
        for i in 31..100 {
            z.zeichne_server(&mut Nichts, [0.0; 2], bei(i as f32 * 0.1));
        }
        assert!(z.ziel.is_none() && z.seite == crate::Seite::Himmel);
        z.klick_irgendwo(&|_, _, _, _| {}, [r[0] + r[2] / 2.0, r[1] + 5.0], bei(10.0));
        let bild = |z: &mut Zustand, neu, s| {
            z.zeichne_reise(
                &mut Nichts,
                &Reise { neu, server: true, beigetreten: !neu, status: "", anteil: None, abbrechen: None, maus: [0.0; 2] },
                bei(s),
            )
        };
        assert!(!bild(&mut z, false, 11.0), "ein Respawn ist keine Reise");
        assert!(bild(&mut z, true, 12.0) && z.ankunft(bei(12.0), true).is_none());
        assert!(bild(&mut z, false, 12.1) && z.ankunft(bei(12.1), true).is_none());
        assert_eq!(z.zielname.as_deref(), Some("Testserver"));
        // Das erste Bild ohne Flug ist schon die Ankunft, und sie endet von selbst.
        assert_eq!(z.ankunft(bei(12.11), true), Some(0.0));
        // Ein langer Hänger am Anfang verbraucht nichts von der Szene, und sie wartet auf ruhige Bilder.
        assert_eq!(z.ankunft(bei(15.0), true), Some(0.0));
        let mut s = 15.0;
        while z.ankunft(bei(s), true) == Some(0.0) {
            s += 0.02;
        }
        assert!((15.1..15.4).contains(&s), "{s}");
        // Auch ein Hänger mittendrin überspringt höchstens ein kleines Stück.
        let vorher = z.ankunft(bei(s + 0.05), true).unwrap();
        s += 2.0;
        assert!(z.ankunft(bei(s), true).unwrap() - vorher < 0.12);
        z.zeichne_ankunft(&mut Nichts, 0.5);
        let mut n = 0;
        while z.ankunft(bei(s), true).is_some() {
            s += 0.05;
            n += 1;
        }
        assert!((55..70).contains(&n), "{n}");
        assert!(z.seite == crate::Seite::Lager && !z.angefragt);
    }
}
