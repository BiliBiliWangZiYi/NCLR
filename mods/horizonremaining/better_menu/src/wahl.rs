//! Was man einstellen kann: ob das Lager überhaupt kommt (F8), ob es sich beim Start erst aufbaut
//! und wie fein es gerechnet wird. Von allein wird es gröber, wenn die Grafikkarte nicht mitkommt.
use mod_api::{ClientHost, Registrar, SettingSpec};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Gibt es diese Datei, bleibt das normale Menü. Sie gilt schon, bevor Mods fragen dürfen.
const AUS: &str = "config/better_menu/aus";
/// Ohne Aufbau, ebenso.
const SOFORT: &str = "config/better_menu/sofort";

struct Schalter {
    datei: &'static str,
    an: AtomicBool,
}
impl Schalter {
    fn neu(datei: &'static str) -> Self {
        Self { datei, an: AtomicBool::new(std::path::Path::new(datei).exists()) }
    }
    fn setze(&self, an: bool) {
        if self.an.swap(an, Relaxed) != an {
            let _ = if an {
                std::fs::create_dir_all("config/better_menu").and_then(|()| std::fs::write(self.datei, ""))
            } else {
                std::fs::remove_file(self.datei)
            };
        }
    }
}
static SCHALTER: LazyLock<[Schalter; 2]> = LazyLock::new(|| [Schalter::neu(AUS), Schalter::neu(SOFORT)]);

pub fn aus() -> bool {
    SCHALTER[0].an.load(Relaxed)
}
/// F8: das Lager oder das normale Menü; auch beim nächsten Start.
pub fn wechsle() {
    SCHALTER[0].setze(!aus());
}
pub fn sofort() -> bool {
    SCHALTER[1].an.load(Relaxed)
}

/// 0 von allein, 1 hoch, 2 mittel, 3 niedrig.
static GUETE: AtomicU32 = AtomicU32::new(0);
static GELESEN: AtomicBool = AtomicBool::new(false);

pub fn melde_an(registrar: &mut dyn Registrar) {
    let t = |k: &str| format!("better_menu.setting.{k}");
    let stufen = [t("quality.auto"), t("quality.high"), t("quality.medium"), t("quality.low")];
    for s in [SettingSpec::choice("quality", t("quality"), stufen, 0), SettingSpec::toggle("intro", t("intro"), true)] {
        if let Err(e) = registrar.register_setting(s) {
            eprintln!("Better Menu: setting not registered: {e}");
        }
    }
}
pub fn geaendert() {
    GELESEN.store(false, Relaxed);
}
pub fn lies(host: &dyn ClientHost) {
    if !GELESEN.swap(true, Relaxed) {
        GUETE.store(host.setting_choice("quality").unwrap_or(0), Relaxed);
        SCHALTER[1].setze(!host.setting_bool("intro").unwrap_or(true));
    }
}

/// Wie viele Pixel gerechnet werden, bevor das Bild auf Fenstergröße kommt, und wie viel größer
/// oder kleiner als das Fenster das höchstens sein darf.
const STUFEN: [(f32, [f32; 2]); 3] = [(9.0e6, [1.0, 2.0]), (4.2e6, [0.75, 1.5]), (1.8e6, [0.5, 1.0])];
/// So viel größer als das Fenster (mit so vielen Pixeln) wird gerechnet.
pub fn feinheit(punkte: f32) -> f32 {
    let stufe = GUETE.load(Relaxed).checked_sub(1).map_or_else(|| messung().stufe, |g| g as usize);
    let (ziel, [von, bis]) = STUFEN[stufe.min(2)];
    (ziel / punkte.max(1.0)).sqrt().clamp(von, bis)
}

struct Messung {
    stufe: usize,
    zuletzt: Option<Instant>,
    maus: ([f32; 2], Option<Instant>),
    ab: Option<Instant>,
    bilder: u32,
    dauer: f32,
}
static MESSUNG: Mutex<Messung> = Mutex::new(Messung { stufe: 0, zuletzt: None, maus: ([0.0; 2], None), ab: None, bilder: 0, dauer: 0.0 });
fn messung() -> std::sync::MutexGuard<'static, Messung> {
    MESSUNG.lock().unwrap_or_else(PoisonError::into_inner)
}
impl Messung {
    /// Ein Bild des Menüs. Gezählt wird nur, solange jemand die Maus bewegt: sonst bremst sich das
    /// Spiel vielleicht selbst. `true`: ab jetzt eine Stufe gröber.
    fn bild(&mut self, maus: [f32; 2], jetzt: Instant) -> bool {
        let seit = |t: Option<Instant>| t.map_or(Duration::MAX, |t| jetzt.saturating_duration_since(t));
        let dt = seit(self.zuletzt.replace(jetzt));
        if maus != self.maus.0 {
            self.maus = (maus, Some(jetzt));
        }
        if dt > Duration::from_secs(1) {
            // Eben erst geöffnet; da wird noch geladen.
            (self.ab, self.bilder, self.dauer) = (Some(jetzt), 0, 0.0);
            return false;
        }
        if seit(self.ab) < Duration::from_secs(5) || seit(self.maus.1) > Duration::from_millis(500) || dt > Duration::from_millis(200) {
            return false;
        }
        self.bilder += 1;
        self.dauer += dt.as_secs_f32();
        if self.dauer < 1.5 {
            return false;
        }
        let zu_langsam = self.dauer / self.bilder as f32 > 1.0 / 45.0;
        (self.bilder, self.dauer) = (0, 0.0);
        if zu_langsam && self.stufe < 2 {
            self.stufe += 1;
            self.ab = Some(jetzt);
            return true;
        }
        false
    }
}
/// Höchstens so viele Bilder will der Spieler; `grenze` steht in den Einstellungen des Spiels.
static GRENZE: AtomicU32 = AtomicU32::new(0);
pub fn melde_grenze(grenze: u32) {
    GRENZE.store(grenze, Relaxed);
}
/// Das Menü zeichnet ein Bild. Antwortet einmal mit der neuen Stufe, wenn es gröber wird.
pub fn miss(maus: [f32; 2], jetzt: Instant) {
    if GUETE.load(Relaxed) == 0 && GRENZE.load(Relaxed) >= 50 {
        messung().bild(maus, jetzt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn laufe(m: &mut Messung, t: &mut Instant, sekunden: f32, bild_ms: u64, bewegt: bool) {
        let bis = *t + Duration::from_secs_f32(sekunden);
        let mut n = 0.0;
        while *t < bis {
            *t += Duration::from_millis(bild_ms);
            n += f32::from(u8::from(bewegt));
            m.bild([n, 0.0], *t);
        }
    }
    #[test]
    fn nur_wer_wirklich_zu_langsam_ist_bekommt_es_groeber() {
        let neu = || Messung { stufe: 0, zuletzt: None, maus: ([0.0; 2], None), ab: None, bilder: 0, dauer: 0.0 };
        let mut t = Instant::now();
        let mut m = neu();
        laufe(&mut m, &mut t, 60.0, 16, true);
        assert_eq!(m.stufe, 0, "60 Bilder sind genug");
        let mut m = neu();
        laufe(&mut m, &mut t, 60.0, 33, false);
        assert_eq!(m.stufe, 0, "niemand da: das Spiel bremst selbst");
        let mut m = neu();
        laufe(&mut m, &mut t, 4.0, 40, true);
        assert_eq!(m.stufe, 0, "am Anfang wird noch geladen");
        laufe(&mut m, &mut t, 4.0, 40, true);
        assert_eq!(m.stufe, 1);
        laufe(&mut m, &mut t, 60.0, 40, true);
        assert_eq!(m.stufe, 2);
    }
    #[test]
    fn feinheit_passt_zum_fenster() {
        assert_eq!(feinheit(1920.0 * 1080.0), 2.0);
        assert!((feinheit(3840.0 * 2160.0) - 1.04).abs() < 0.01);
    }
}
