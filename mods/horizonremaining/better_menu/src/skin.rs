//! Der Skin der Figur: der des eigenen Kontos, oder einer aus dem Ordner `config/better_menu/skins`.
//! Dateien lassen sich ins Fenster ziehen, Skins anderer Spieler über ihren Namen holen.
use crate::fahrt::bruecke;
use crate::sprache::t as tr;
use crate::gesicht::{AUGE, MUND, Maske, PUPILLE};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

pub const ORDNER: &str = "config/better_menu/skins";
const GESICHTER: &str = "config/better_menu/gesichter";
const EINSTELLUNG: &str = "config/better_menu/skin.txt";
/// Der zuletzt gesehene Skin des Kontos, damit die Figur beim nächsten Start gleich stimmt.
const KONTO_DATEI: &str = "config/better_menu/konto.png";
/// Bis 1.2.1 lag alles einzeln in `config` und hieß noch wie das Menü früher.
fn ziehe_um() {
    for (alt, neu) in [("skins", ORDNER), ("gesichter", GESICHTER), ("skin.txt", EINSTELLUNG), ("konto.png", KONTO_DATEI)] {
        let alt = format!("config/winterlager-{alt}");
        if Path::new(&alt).exists() && !Path::new(neu).exists() {
            let _ = std::fs::create_dir_all("config/better_menu").and_then(|()| std::fs::rename(&alt, neu));
        }
    }
}
/// Ersatz, solange noch kein Skin da ist; den hat das Spiel immer.
pub const ERSATZ: &str = "entity/player/wide/steve";

/// Welche Textur einspringt, wenn der Skin noch nicht im Atlas liegt.
pub fn ersatz(name: &str) -> Option<&'static str> {
    name.starts_with("skins/").then_some(ERSATZ)
}

/// Ein fertig gelesener Skin.
#[derive(Clone)]
pub struct Haut {
    /// Name der Textur im Spiel.
    pub ort: String,
    /// 64 mal 64 Pixel, RGBA.
    pub rgba: Arc<Vec<u8>>,
    pub schmal: bool,
    pub png: Arc<Vec<u8>>,
}
impl Haut {
    fn neu(png: Vec<u8>, schmal: Option<bool>) -> Option<Self> {
        if !masse_stimmen(&png) {
            return None;
        }
        let rgba = (bruecke()?.haut)(&png)?;
        if rgba.len() != 64 * 64 * 4 {
            return None;
        }
        // Bei schmalen Armen bleibt die letzte Spalte des Arms im Bild leer.
        let leer = || (20..32).all(|y| (54..56).all(|x| rgba[(y * 64 + x) * 4 + 3] == 0));
        let schmal = schmal.unwrap_or_else(leer);
        let summe = |start: u64| rgba.iter().fold(start, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
        let (a, b) = (summe(0xcbf2_9ce4_8422_2325), summe(0x9e37_79b9_7f4a_7c15));
        Some(Self { ort: format!("skins/{a:016x}{b:016x}{:08x}", (a >> 7) as u32), rgba: Arc::new(rgba), schmal, png: Arc::new(png) })
    }
    /// Ein Pixel; durchsichtig heißt `None`.
    pub fn farbe(&self, x: usize, y: usize) -> Option<u32> {
        let p = &self.rgba[(y * 64 + x) * 4..][..4];
        (p[3] > 127).then(|| 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
    }
}

/// Nur echte Skins: PNG, 64 mal 64 oder 64 mal 32.
fn masse_stimmen(png: &[u8]) -> bool {
    let zahl = |i: usize| png.get(i..i + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    png.starts_with(b"\x89PNG") && zahl(16) == Some(64) && matches!(zahl(20), Some(32 | 64))
}

#[derive(Clone)]
pub struct Eintrag {
    pub datei: String,
    pub haut: Haut,
}

#[derive(Default)]
pub struct Skins {
    gelesen: bool,
    /// Zählt hoch, wenn sich die Figur ändert.
    pub nummer: u32,
    pub konto_name: Option<String>,
    pub konto: Option<Haut>,
    konto_seit: Option<Instant>,
    /// Die gewählte Datei; `None` ist das eigene Konto.
    pub wahl: Option<String>,
    pub liste: Vec<Eintrag>,
    /// Dateien, bei denen die Arme von Hand umgestellt sind.
    arme: Vec<(String, bool)>,
    pub meldung: Option<(String, bool, Instant)>,
    pub laeuft: bool,
}

static SKINS: Mutex<Option<Skins>> = Mutex::new(None);
pub fn mit<T>(f: impl FnOnce(&mut Skins) -> T) -> T {
    let mut s: MutexGuard<'_, Option<Skins>> = SKINS.lock().unwrap_or_else(PoisonError::into_inner);
    let s = s.get_or_insert_with(Skins::default);
    if !s.gelesen && bruecke().is_some() {
        s.gelesen = true;
        s.lies();
        s.frage_konto();
    }
    f(s)
}

/// Der Skin, den die Figur im Menü trägt.
pub fn aktuell() -> Option<Haut> {
    mit(|s| s.aktuell().cloned())
}
pub fn nummer() -> u32 {
    mit(|s| s.nummer)
}

impl Skins {
    fn lies(&mut self) {
        ziehe_um();
        let text = std::fs::read_to_string(EINSTELLUNG).unwrap_or_default();
        let mut konto_schmal = None;
        for z in text.lines() {
            match z.split_once('=') {
                Some(("wahl", d)) if !d.is_empty() => self.wahl = Some(d.to_owned()),
                Some(("konto", a)) => konto_schmal = Some(a == "schmal"),
                Some(("breit", d)) => self.arme.push((d.to_owned(), false)),
                Some(("schmal", d)) => self.arme.push((d.to_owned(), true)),
                _ => {}
            }
        }
        self.konto = std::fs::read(KONTO_DATEI).ok().and_then(|p| Haut::neu(p, konto_schmal));
        self.konto_name = bruecke().and_then(|b| (b.konto)());
        self.lies_ordner();
        self.nummer += 1;
    }
    pub fn lies_ordner(&mut self) {
        let mut namen: Vec<String> = std::fs::read_dir(ORDNER)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.to_lowercase().ends_with(".png"))
            .take(200)
            .collect();
        namen.sort_by_key(|n| n.to_lowercase());
        let arme = &self.arme;
        self.liste = namen
            .into_iter()
            .filter_map(|datei| {
                let schmal = arme.iter().find(|a| a.0 == datei).map(|a| a.1);
                let haut = Haut::neu(std::fs::read(Path::new(ORDNER).join(&datei)).ok()?, schmal)?;
                Some(Eintrag { datei, haut })
            })
            .collect();
    }
    fn speichere(&self) {
        let mut t = String::new();
        if let Some(w) = &self.wahl {
            t += &format!("wahl={w}\n");
        }
        if let Some(k) = &self.konto {
            t += if k.schmal { "konto=schmal\n" } else { "konto=breit\n" };
        }
        for (d, s) in &self.arme {
            t += &format!("{}={d}\n", if *s { "schmal" } else { "breit" });
        }
        let _ = std::fs::create_dir_all("config/better_menu");
        let _ = std::fs::write(EINSTELLUNG, t);
    }
    pub fn aktuell(&self) -> Option<&Haut> {
        self.wahl.as_ref().and_then(|w| self.liste.iter().find(|e| e.datei == *w)).map(|e| &e.haut).or(self.konto.as_ref())
    }
    pub fn waehle(&mut self, datei: Option<String>) {
        self.wahl = datei;
        self.nummer += 1;
        self.speichere();
    }
    pub fn melde(&mut self, text: impl Into<String>, gut: bool) {
        self.meldung = Some((text.into(), gut, Instant::now()));
    }
    /// Fragt nach dem Skin des Kontos, höchstens einmal in der Minute.
    pub fn frage_konto(&mut self) {
        let Some(b) = bruecke() else { return };
        if self.konto_name.is_none() || self.konto_seit.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        self.konto_seit = Some(Instant::now());
        let _ = std::thread::Builder::new().name("better-menu-skin".into()).spawn(move || {
            let wer = (b.konto)();
            let Some((png, schmal)) = (b.konto_skin)() else { return };
            let Some(haut) = Haut::neu(png, Some(schmal)) else { return };
            mit(|s| {
                // Inzwischen kann ein anderes Konto gewählt sein.
                if s.konto_name == wer {
                    s.setze_konto(haut);
                }
            });
        });
    }
    fn setze_konto(&mut self, haut: Haut) {
        if self.konto.as_ref().is_some_and(|k| k.ort == haut.ort && k.schmal == haut.schmal) {
            return;
        }
        if crate::konto::ist_startkonto() {
            let _ = std::fs::create_dir_all("config/better_menu");
            let _ = std::fs::write(KONTO_DATEI, &*haut.png);
        }
        self.konto = Some(haut);
        self.nummer += 1;
        self.speichere();
    }
    /// Es gilt jetzt ein anderes Konto: dessen Name und dessen Skin.
    pub fn anderes_konto(&mut self) {
        self.konto_name = bruecke().and_then(|b| (b.konto)());
        self.konto = None;
        self.konto_seit = None;
        self.waehle(None);
        self.frage_konto();
    }
    /// Lässt eine Datei aussuchen und zieht sie an.
    pub fn suche_datei(&mut self) {
        if self.laeuft {
            return;
        }
        self.laeuft = true;
        let los = std::thread::Builder::new().name("better-menu-datei".into()).spawn(|| {
            let wahl = crate::datei::waehle_png();
            mit(|s| {
                s.laeuft = false;
                match wahl {
                    Ok(Some(pfad)) => s.nimm_datei(&pfad),
                    Ok(None) => {}
                    Err(grund) => s.melde(grund, false),
                }
            });
        });
        self.laeuft = los.is_ok();
    }
    pub fn nimm_datei(&mut self, pfad: &Path) {
        // Ein Skin ist winzig; Riesiges gar nicht erst lesen.
        if std::fs::metadata(pfad).is_ok_and(|m| m.len() > 1 << 20) {
            self.melde(tr("Die Datei ist zu groß für einen Skin.", "That file is too big for a skin."), false);
        } else if let Ok(bytes) = std::fs::read(pfad) {
            let name = pfad.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.nimm(&name, bytes, None);
        } else {
            self.melde(tr("Die Datei ließ sich nicht lesen.", "Could not read that file."), false);
        }
    }
    /// Legt einen Skin in den Ordner und zieht ihn an.
    pub fn nimm(&mut self, name: &str, png: Vec<u8>, schmal: Option<bool>) {
        let Some(haut) = Haut::neu(png, schmal) else {
            self.melde(tr("Das ist kein Skin. Er muss ein PNG mit 64x64 Pixeln sein.", "Not a skin. It must be a PNG of 64x64 pixels."), false);
            return;
        };
        let name: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).take(40).collect();
        let name = if name.trim().is_empty() { "Skin" } else { name.trim() };
        // Nichts überschreiben: derselbe Skin bleibt derselbe, ein anderer bekommt eine Nummer.
        let mut datei = format!("{name}.png");
        for n in 2..100 {
            match std::fs::read(Path::new(ORDNER).join(&datei)) {
                Ok(da) if da != *haut.png => datei = format!("{name} {n}.png"),
                _ => break,
            }
        }
        if std::fs::create_dir_all(ORDNER).and_then(|()| std::fs::write(Path::new(ORDNER).join(&datei), &*haut.png)).is_err() {
            self.melde(tr("Der Skin ließ sich nicht speichern.", "Could not save the skin."), false);
            return;
        }
        if let Some(s) = schmal {
            self.arme.retain(|a| a.0 != datei);
            self.arme.push((datei.clone(), s));
        }
        self.lies_ordner();
        self.waehle(Some(datei));
        self.melde(tr(format!("„{name}“ ist angezogen."), format!("Now wearing \"{name}\".")), true);
    }
    pub fn arme_wechseln(&mut self) {
        let Some(w) = self.wahl.clone() else { return };
        let Some(e) = self.liste.iter_mut().find(|e| e.datei == w) else { return };
        e.haut.schmal = !e.haut.schmal;
        let s = e.haut.schmal;
        self.arme.retain(|a| a.0 != w);
        self.arme.push((w, s));
        self.nummer += 1;
        self.speichere();
    }
    pub fn loesche(&mut self) {
        let Some(w) = self.wahl.clone() else { return };
        if std::fs::remove_file(Path::new(ORDNER).join(&w)).is_ok() {
            self.arme.retain(|a| a.0 != w);
            self.lies_ordner();
            self.waehle(None);
            self.melde(tr("Gelöscht.", "Deleted."), true);
        }
    }
    /// Holt den Skin eines Spielers über seinen Namen.
    pub fn hole(&mut self, name: &str) {
        let (Some(b), false) = (bruecke(), self.laeuft) else { return };
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        self.laeuft = true;
        self.melde(tr(format!("Suche „{name}“ ..."), format!("Looking for \"{name}\" ...")), true);
        let los = std::thread::Builder::new().name("better-menu-skin".into()).spawn(move || {
            let da = (b.name_skin)(&name);
            mit(|s| {
                s.laeuft = false;
                match da {
                    Some((name, png, schmal)) => s.nimm(&name, png, Some(schmal)),
                    None => s.melde(tr(format!("Zu „{name}“ wurde kein Skin gefunden."), format!("No skin found for \"{name}\".")), false),
                }
            });
        });
        self.laeuft = los.is_ok();
    }
    /// Setzt den gewählten Skin als echten Skin des Minecraft-Kontos.
    pub fn uebernimm(&mut self) {
        let (Some(b), false) = (bruecke(), self.laeuft) else { return };
        let Some(haut) = self.wahl.is_some().then(|| self.aktuell().cloned()).flatten() else { return };
        // Der bisherige Skin kommt in den Ordner, damit man zurück kann.
        if let Some(alt) = self.konto.clone()
            && alt.ort != haut.ort
            && !self.liste.iter().any(|e| e.haut.ort == alt.ort)
        {
            let datei = format!("{} {}.png", tr("Vorher", "Previous"), &alt.ort[6..12]);
            let _ = std::fs::write(Path::new(ORDNER).join(&datei), &*alt.png);
            self.arme.push((datei, alt.schmal));
            self.lies_ordner();
        }
        // Steckt im jetzigen Skin ein Cape für alle, zieht es in den neuen mit um.
        let mit_cape = crate::cape::zieht_um(self.konto.as_ref().map(|k| k.rgba.as_slice()), &haut.rgba);
        let haut = mit_cape.and_then(|png| Haut::neu(png, Some(haut.schmal))).unwrap_or(haut);
        self.laeuft = true;
        self.melde(tr("Dein Skin wird geändert ...", "Changing your skin ..."), true);
        let los = std::thread::Builder::new().name("better-menu-skin".into()).spawn(move || {
            let ergebnis = (b.hochladen)(&haut.png, haut.schmal);
            mit(|s| {
                s.laeuft = false;
                match ergebnis {
                    Ok(()) => {
                        s.konto_seit = Some(Instant::now());
                        s.setze_konto(haut);
                        s.waehle(None);
                        s.melde(tr("Fertig! Auf Servern sieht man ihn, sobald du neu beitrittst.", "Done! Servers show it once you rejoin."), true);
                    }
                    Err(grund) => s.melde(grund, false),
                }
            });
        });
        self.laeuft = los.is_ok();
    }
}

fn masken_datei(h: &Haut) -> PathBuf {
    Path::new(GESICHTER).join(format!("{}.txt", h.ort.trim_start_matches("skins/")))
}
/// Das Gesicht zum Skin: selbst eingestellt, sonst geraten.
pub fn maske() -> Maske {
    let haut = mit(|s| s.aktuell().cloned());
    let Some(h) = haut else { return Maske::leer() };
    let lies = |p: &Path| std::fs::read_to_string(p).ok().and_then(|t| Maske::lies(&t));
    lies(&masken_datei(&h)).unwrap_or_else(|| rate(&h))
}
pub fn merke_maske(m: &Maske) {
    if let Some(h) = aktuell() {
        let _ = std::fs::create_dir_all(GESICHTER);
        let _ = std::fs::write(masken_datei(&h), m.text());
    }
}

/// Sucht zwei gespiegelte Augen im Gesicht und darunter einen Mund. Lieber nichts als etwas
/// Falsches: ohne klare Augen bleibt das Gesicht ruhig.
pub fn rate(h: &Haut) -> Maske {
    let px = |x: usize, y: usize| h.farbe(8 + x, 8 + y).map_or([0i32; 3], |c| [16, 8, 0].map(|s| (c >> s & 255) as i32));
    let weit = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    let hell = |a: [i32; 3]| a[0] + a[1] + a[2];
    let hut = |x: usize, y: usize| h.farbe(40 + x, 8 + y).is_some();
    let mut m = Maske::leer();
    for y in [4, 3, 5] {
        // Die Haut ist die Farbe zwischen den Augen.
        let haut = px(3, y);
        if weit(haut, px(4, y)) > 60 || (1..7).any(|x| hut(x, y)) {
            continue;
        }
        let paar = |x: usize| weit(px(x, y), px(7 - x, y)) < 60;
        let (aussen, innen) = (px(1, y), px(2, y));
        if !paar(1) || !paar(2) || weit(aussen, haut) < 70 && weit(innen, haut) < 70 || weit(aussen, innen) < 70 {
            continue;
        }
        let bunt = |a: [i32; 3]| a[0].max(a[1]).max(a[2]) - a[0].min(a[1]).min(a[2]);
        let pupille = if weit(aussen, haut) < 70 {
            2
        } else if weit(innen, haut) < 70 {
            1
        } else if (bunt(aussen) - bunt(innen)).abs() > 110 {
            // Eine kräftige Farbe ist die Pupille, auch neben Schwarz.
            if bunt(aussen) > bunt(innen) { 1 } else { 2 }
        } else if hell(aussen) < hell(innen) {
            1
        } else {
            2
        };
        for x in [1, 2] {
            if weit(px(x, y), haut) >= 70 {
                let art = if x == pupille { PUPILLE } else { AUGE };
                (m.feld[y * 8 + x], m.feld[y * 8 + 7 - x]) = (art, art);
            }
        }
        for z in [y + 2, y + 1] {
            if z < 8 && !hut(3, z) && weit(px(3, z), px(4, z)) < 40 && weit(px(3, z), haut) > 45 && weit(px(3, z), px(1, z)) > 45 {
                (m.feld[z * 8 + 3], m.feld[z * 8 + 4]) = (MUND, MUND);
                break;
            }
        }
        break;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn haut(gesicht: [&str; 8]) -> Haut {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for (y, z) in gesicht.iter().enumerate() {
            for (x, c) in z.chars().enumerate() {
                let f = match c {
                    'w' => [255, 255, 255],
                    'b' => [70, 60, 150],
                    'm' => [110, 60, 45],
                    'h' => [45, 30, 15],
                    's' => [8, 8, 10],
                    'c' => [24, 240, 255],
                    'x' => [255, 255, 255],
                    _ => [180, 135, 110],
                };
                let i = ((8 + y) * 64 + 8 + x) * 4;
                rgba[i..i + 3].copy_from_slice(&f);
                rgba[i + 3] = 255;
            }
        }
        Haut { ort: String::new(), rgba: Arc::new(rgba), schmal: false, png: Arc::default() }
    }

    #[test]
    fn augen_und_mund_werden_gefunden() {
        let m = rate(&haut(["hhhhhhhh", "hhhhhhhh", "h......h", "........", ".wb..bw.", "........", "...mm...", "........"]));
        assert_eq!((m.feld[33], m.feld[34], m.feld[37], m.feld[38]), (AUGE, PUPILLE, PUPILLE, AUGE));
        assert_eq!((m.feld[51], m.feld[52]), (MUND, MUND));
        assert_eq!(m.feld.iter().filter(|a| **a != 0).count(), 6);
    }

    #[test]
    fn beim_panda_sind_die_bunten_pixel_die_pupillen() {
        let m = rate(&haut(["ssxxxxss", "ssxxxxss", "xxxxxxxx", "xssxxssx", "sscxxcss", "ssxxxxss", "xxxssxxx", "xxxxxxxx"]));
        assert_eq!(m, Maske::panda());
    }

    #[test]
    fn ohne_klares_gesicht_bleibt_es_ruhig() {
        assert_eq!(rate(&haut(["hhhhhhhh"; 8])), Maske::leer());
        assert_eq!(rate(&haut([".wb..m..", "........", "........", "........", ".w...b..", "........", "........", "........"])), Maske::leer());
    }

    #[test]
    fn nur_echte_skins_gelten() {
        let kopf = |w: u8, h: u8| [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &[0, 0, 0, w, 0, 0, 0, h]].concat();
        assert!(masse_stimmen(&kopf(64, 64)) && masse_stimmen(&kopf(64, 32)));
        assert!(!masse_stimmen(&kopf(128, 128)) && !masse_stimmen(b"GIF89a") && !masse_stimmen(&[]));
    }
}
