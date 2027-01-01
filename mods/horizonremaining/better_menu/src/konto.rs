//! Mit welchem Konto man auf Server geht, und zwei Einstellungen des Spiels, die das Menü anbietet.
//!
//! Die Konten kommen fertig angemeldet vom Launcher, der sie dem Spiel für Splitscreen mitgibt. Die
//! Mod merkt sie sich nur im Speicher, zeigt nur die Namen und schreibt nichts davon auf.
use crate::fahrt::bruecke;
use crate::skin;
use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Eine Anmeldung des Spiels; was darin steht, geht die Mod nichts an.
pub type Sitzung = Arc<dyn Any + Send + Sync>;

#[derive(Default)]
struct Konten {
    weitere: Vec<(String, Sitzung)>,
    wahl: Option<String>,
    /// Automatisch neu verbinden, Splitscreen: so steht es im Spiel, und so soll es werden.
    ist: [bool; 2],
    soll: Option<[bool; 2]>,
}
static KONTEN: Mutex<Option<Konten>> = Mutex::new(None);
fn mit<T>(f: impl FnOnce(&mut Konten) -> T) -> T {
    let mut k: MutexGuard<'_, Option<Konten>> = KONTEN.lock().unwrap_or_else(PoisonError::into_inner);
    f(k.get_or_insert_with(Konten::default))
}

/// Beim Start: die weiteren angemeldeten Konten.
pub fn merke(weitere: Vec<(String, Sitzung)>) {
    mit(|k| k.weitere = weitere);
}
/// Die gewählte Anmeldung; `None` ist das Konto, mit dem das Spiel gestartet wurde.
pub fn gewaehlt() -> Option<Sitzung> {
    mit(|k| k.weitere.iter().find(|w| Some(&w.0) == k.wahl.as_ref()).map(|w| w.1.clone()))
}
/// Alle Namen, das Startkonto zuerst, und welcher gerade gilt.
pub fn liste() -> Vec<(String, bool)> {
    let start = bruecke().and_then(|b| (b.startkonto)());
    mit(|k| {
        let mut alle: Vec<_> = start.into_iter().map(|n| (n, k.wahl.is_none())).collect();
        alle.extend(k.weitere.iter().map(|w| (w.0.clone(), Some(&w.0) == k.wahl.as_ref())));
        alle
    })
}
/// Wechselt zum Konto Nummer `n` aus [`liste`].
pub fn waehle(n: usize) {
    mit(|k| k.wahl = n.checked_sub(1).and_then(|n| k.weitere.get(n)).map(|w| w.0.clone()));
    skin::mit(skin::Skins::anderes_konto);
}
pub fn ist_startkonto() -> bool {
    mit(|k| k.wahl.is_none())
}

pub const RECONNECT: usize = 0;
pub const SPLITSCREEN: usize = 1;
pub fn an(was: usize) -> bool {
    mit(|k| k.soll.unwrap_or(k.ist)[was])
}
pub fn schalte(was: usize) {
    mit(|k| {
        let mut s = k.soll.unwrap_or(k.ist);
        s[was] = !s[was];
        k.soll = Some(s);
    });
}
/// Das Spiel sagt jedes Bild, was gilt, und bekommt zurück, was es ändern soll.
pub fn abgleich(ist: [bool; 2]) -> Option<[bool; 2]> {
    mit(|k| {
        k.ist = ist;
        k.soll.take().filter(|s| *s != ist)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ein_schalter_geht_genau_einmal_ans_spiel() {
        assert_eq!(abgleich([false, false]), None);
        schalte(RECONNECT);
        assert!(an(RECONNECT) && !an(SPLITSCREEN));
        assert_eq!(abgleich([false, false]), Some([true, false]));
        assert_eq!(abgleich([true, false]), None);
        schalte(RECONNECT);
        schalte(RECONNECT);
        assert_eq!(abgleich([true, false]), None);
    }
}
