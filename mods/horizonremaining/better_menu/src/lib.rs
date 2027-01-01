//! Better Menu: ein lebendiges 3D-Hauptmenü für Horizon.
//!
//! Ein verschneiter Lagerplatz am zugefrorenen See, unter Nordlichtern. Beim Start baut sich die
//! Welt Block für Block auf und der eigene Spieler landet am Feuer. Fast alles lässt sich
//! anklicken: Feuer, Schneegolem, Eisbärjunges, Kaninchen, Zelt, Raketenfass, Eisloch, die eigene
//! Figur und der Schnee. F8 schaltet zum normalen Menü und zurück.
mod compat;
use compat::DrawCompat;
pub mod buehne;
pub mod cape;
pub mod capeseite;
pub mod fahrt;
pub mod figuren;
pub mod gesicht;
pub mod glas;
pub mod haltung;
pub mod datei;
pub mod konto;
pub mod kontoseite;
pub mod panda;
pub mod schatten;
pub mod skin;
pub mod skinseite;
pub mod sprache;
pub mod wahl;
pub mod szene;
pub mod welten;
pub mod wuerfel;

use mod_api::{
    ClientHost, ClientTickPreEvent, CursorShape, DrawContext, Flow, ModelPart,
    GuiVertex, Hooks, NativeTitleResult,
    ScreenAction, ScreenActionPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenRenderPreEvent, SoundPlay, Text, TitleRequest, CameraPoseEvent, RenderPlayerPreEvent, RenderGuiPreEvent,
    ClientPlayerLoggingInEvent, GuiRenderPostEvent, MenuBackgroundEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenCharTypedPreEvent, ScreenFilesDroppedEvent, CameraDistanceEvent, CameraType, ReloadOverlayEvent,
};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use figuren::{Blatt, Lage, beuge, sammle, stelle, sammle_spieler, spieler, wuerfel};
use gesicht::Maske;
use sprache::t as tr;
use szene::*;

const TEXTE: [(&str, &str); 5] = [
    ("menu.singleplayer", "Singleplayer"),
    ("menu.multiplayer", "Multiplayer"),
    ("horizon.pages.mods", "Mods"),
    ("menu.options", "Options..."),
    ("menu.quit", "Quit Game"),
];
/// Dauer eines Kameraflugs in Sekunden.
const FLUG: f32 = 1.9;
/// Zurück aus der Eishalle läuft der Sturz rückwärts; so lange dauert das.
const AUFSTIEG: f32 = 1.7;
/// Wann beim Aufbau Feuer, Tiere, Spieler und Knöpfe kommen, und wann alles steht.
const ZUENDUNG: f32 = 1.75;
const TIERE_DA: [f32; 3] = [1.9, 2.05, 2.2];
const LANDUNG: f32 = 2.75;
const KNOEPFE_DA: f32 = 2.7;
const FERTIG: f32 = 3.4;
/// Ab hier fällt kein Block der Landschaft mehr.
const STEHT: f32 = 4.0;

/// Welche Modelle das Spiel hat, nach Namen wie `polar_bear#main`.
pub type Modelle<'a> = &'a dyn Fn(&str) -> Option<ModelPart>;

/// Ein Ton: Name, Lautstärke, Tonhöhe und Verzögerung in Ticks.
pub type Ton<'a> = &'a dyn Fn(&str, f32, f32, u32);

fn wunsch(knopf: usize) -> TitleRequest {
    match knopf {
        0 => TitleRequest::WorldList,
        1 => TitleRequest::ServerList,
        2 => TitleRequest::Mods,
        3 => TitleRequest::Options,
        LISTE_DIREKT => TitleRequest::ServerList,
        _ => TitleRequest::Quit,
    }
}

/// Ein Winkel auf dem kürzesten Weg, -π bis π.
fn winkel(w: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (w + t / 2.0).rem_euclid(t) - t / 2.0
}

fn argb(c: P3, a: f32) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(a) << 24 | b(c[0]) << 16 | b(c[1]) << 8 | b(c[2])
}
fn rgb(v: u32) -> P3 {
    [16, 8, 0].map(|s| (v >> s & 255) as f32 / 255.0)
}

/// Womit man spielen kann.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ding {
    Feuer,
    Golem,
    Baer,
    Kaninchen,
    Zelt,
    Fass,
    Eisloch,
    Spieler,
}
const DINGE: [(Ding, &str, &str); 8] = [
    (Ding::Spieler, "Das bist du!", "That's you!"),
    (Ding::Baer, "Eisbärjunges streicheln", "Pet the polar bear cub"),
    (Ding::Feuer, "Holz nachlegen", "Add firewood"),
    (Ding::Kaninchen, "Kaninchen", "Rabbit"),
    (Ding::Fass, "Rakete starten", "Launch a rocket"),
    (Ding::Golem, "Schneegolem", "Snow golem"),
    (Ding::Zelt, "Licht an oder aus", "Toggle the light"),
    (Ding::Eisloch, "Angeln", "Go fishing"),
];

/// Ein kleines Teilchen mit Startort, Geschwindigkeit und Schwerkraft.
struct Funke {
    p: P3,
    v: P3,
    geboren: f32,
    leben: f32,
    groesse: f32,
    farbe: P3,
    schwere: f32,
    herz: bool,
}

/// Ein Schneeball im Flug von einem Ort zum anderen.
struct Ball {
    von: P3,
    nach: P3,
    start: f32,
    dauer: f32,
    trifft_spieler: bool,
}

/// Was das Eisbärjunge gerade tut.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tut {
    Steht,
    Laeuft,
    Sitzt,
    Liegt,
    /// Sitzt beim Spieler und wird gestreichelt.
    Kuschelt,
}

/// Welche Seite des Menüs offen ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seite {
    Lager,
    /// Der Gesichts-Editor.
    Gesicht,
    /// Ein anderer Skin.
    Skin,
    /// Ein anderes Cape.
    Cape,
    /// Ein anderes Konto.
    Konto,
    /// Die Serverauswahl.
    Himmel,
}

struct Baer {
    tut: Tut,
    seit: f32,
    bis: f32,
    weg: Vec<P3>,
    /// Platz auf dem Rundweg.
    platz: usize,
    ort: P3,
    dreh: f32,
    gerufen: bool,
}

/// Was das Menü sich von Bild zu Bild merkt.
pub struct Zustand {
    flaechen: Vec<Flaeche>,
    /// Beginn des Aufbaus; alle Zeiten der Szene zählen ab hier.
    beginn: Instant,
    zuletzt: Option<Instant>,
    flug: Option<(usize, Instant)>,
    angefragt: bool,
    groesse: [f32; 2],
    modelle_halb: bool,
    kamera: Option<Kamera>,
    ziele: Vec<(Ding, [f32; 4])>,
    funken: Vec<Funke>,
    baelle: Vec<Ball>,
    raketen: Vec<(f32, P3, u32)>,
    fisch: f32,
    glut: f32,
    zelt_an: bool,
    huepfer: [f32; 2],
    kaninchen: (usize, usize, f32),
    marken: u32,
    saat: u32,
    /// Spieler, Schneegolem, Eisbärjunges, Kaninchen; erst beim ersten Bild geladen.
    modelle: Option<[Option<ModelPart>; 4]>,
    /// Textur und schmale Arme der Figur, und zu welchem Stand von [`skin`] das gehört.
    pub skin: (String, bool),
    capeseite: capeseite::CapeSeite,
    /// Wie weit die Figur sich umgedreht hat, um ihr Cape zu zeigen.
    ruecken: f32,
    zuletzt_bild: Option<Instant>,
    skin_nr: u32,
    wurf: f32,
    baer: Baer,
    letzte: f32,
    getroffen: f32,
    gestaunt: f32,
    /// Welcher Knopf gerade seine Szene spielt, und wie weit sie ist (0 bis 1).
    szene: Option<(usize, f32)>,
    pub seite: Seite,
    seite_seit: Instant,
    /// Wie weit der Aufbau schon war, als das Spiel noch lud.
    frueh: Option<f32>,
    /// Bei der Ankunft schaut die Kamera kurz von außen; das merkt sich, ob sie zurück muss.
    von_aussen: bool,
    /// Die fertige Landschaft für die Grafikkarte.
    vorrat: Option<std::sync::Arc<buehne::Vorrat>>,
    /// Wie nah die Kamera der Figur gerade ist; ganz nah wird sie nicht gezeichnet.
    naehe: f32,
    /// Seit wann man die Welt verlässt, und ob das Spiel schon trennt.
    verlaesst: Option<(Instant, bool)>,
    /// Die Serverliste des Spiels: 0 nicht gewollt, 1 angefordert, 2 offen.
    liste: u8,
    /// Von der Serverliste des Spiels zurück in die Eishalle.
    umleiten: bool,
    seite_war_gesicht: bool,
    /// Zeigt die Kamera die ganze Figur statt nur das Gesicht?
    ganz: bool,
    /// Welche Pixel des Gesichts sich bewegen, und womit gerade gemalt wird.
    pub maske: Maske,
    pinsel: u8,
    spiegeln: bool,
    probe: bool,
    /// Serverseite: aufgeschlagenes Blatt, anklickbare Flächen, angeflogener Server.
    wahl: usize,
    gleitet: f32,
    treffer: Vec<([f32; 4], welten::Ziel)>,
    ziel: Option<(usize, Instant)>,
    zielname: Option<String>,
    /// Der Sturz beim Beitreten: Beginn und letztes Bild; danach die Ankunft.
    reise: Option<(Instant, Instant)>,
    reise_im_bild: bool,
    balken: f32,
    angekommen: Option<Instant>,
    /// Vor der Ankunft: letztes Bild, gewartete Zeit und wie viele Bilder zuletzt glatt liefen.
    wartet: Option<(Instant, f32, u8)>,
    /// Das letzte Bild einer Szene; damit Hänger nichts überspringen.
    takt: Instant,
    skinseite: skinseite::SkinSeite,
    /// Seit wann der Spieler aus der Eishalle wieder nach oben kommt.
    rueck: Option<Instant>,
    /// Die Beschreibung des gewählten Servers, schon in Zeilen geteilt.
    motd: Option<(String, Vec<Text>)>,
    /// Den Kanal im Browser öffnen; das Spiel fragt vorher nach.
    oeffne: bool,
    /// Ist die Auswahl über dem Skin-Knopf aufgeklappt?
    auswahl: bool,
    konto_platz: [f32; 4],
    /// Etwas anderes liegt über dem Menü: nur die Szene zeichnen, keine Knöpfe.
    verdeckt: bool,
}

impl Zustand {
    pub fn neu(jetzt: Instant) -> Self {
        Self {
            flaechen: Vec::new(),
            beginn: jetzt,
            zuletzt: None,
            flug: None,
            angefragt: false,
            groesse: [0.0; 2],
            modelle_halb: false,
            kamera: None,
            ziele: Vec::new(),
            funken: Vec::new(),
            baelle: Vec::new(),
            raketen: Vec::new(),
            fisch: -99.0,
            glut: -99.0,
            zelt_an: true,
            huepfer: [-99.0; 2],
            kaninchen: (0, 0, -99.0),
            marken: 0,
            saat: 1,
            modelle: None,
            skin: (skin::ERSATZ.to_owned(), false),
            capeseite: Default::default(),
            ruecken: 0.0,
            zuletzt_bild: None,
            skin_nr: 0,
            skinseite: Default::default(),
            wartet: None,
            takt: jetzt,
            rueck: None,
            motd: None,
            oeffne: false,
            auswahl: false,
            konto_platz: [0.0; 4],
            verdeckt: false,
            wurf: -99.0,
            baer: Baer { tut: Tut::Sitzt, seit: 0.0, bis: 6.0, weg: Vec::new(), platz: 0, ort: BAER, dreh: 0.12, gerufen: false },
            letzte: 0.0,
            getroffen: -99.0,
            gestaunt: -99.0,
            szene: None,
            seite: Seite::Lager,
            seite_seit: jetzt,
            frueh: None,
            von_aussen: false,
            vorrat: None,
            naehe: 9.0,
            verlaesst: None,
            liste: 0,
            umleiten: false,
            seite_war_gesicht: false,
            ganz: false,
            maske: Maske::leer(),
            pinsel: gesicht::AUGE,
            spiegeln: true,
            probe: true,
            wahl: 0,
            gleitet: 0.0,
            treffer: Vec::new(),
            ziel: None,
            zielname: None,
            reise: None,
            reise_im_bild: false,
            balken: 0.0,
            angekommen: None,
        }
    }

    fn zeit(&self, jetzt: Instant) -> f32 {
        jetzt.saturating_duration_since(self.beginn).as_secs_f32()
    }
    fn z(&mut self) -> f32 {
        self.saat = self.saat.wrapping_add(1);
        zufall(self.saat)
    }
    /// `true` genau einmal je Aufbau, sobald `t` vorbei ist.
    fn einmal(&mut self, nr: u32, zeit: f32, t: f32) -> bool {
        let neu = zeit >= t && self.marken & 1 << nr == 0;
        if neu {
            self.marken |= 1 << nr;
        }
        neu
    }

    fn hopp(&mut self, zeit: f32) {
        let (_, da, _) = self.kaninchen;
        // Zum letzten Platz ist der Weg vom Feuer versperrt, außer von vorne.
        let ziele: &[usize] = match da {
            0 => &[1, 2],
            1 => &[0, 3],
            2 => &[0],
            _ => &[1],
        };
        let weiter = ziele[(self.z() * ziele.len() as f32) as usize % ziele.len()];
        self.kaninchen = (da, weiter, zeit);
    }

    /// Das Eigenleben der Tiere.
    fn leben(&mut self, ton: Ton<'_>, zeit: f32) {
        let dt = (zeit - self.letzte).clamp(0.0, 0.1);
        self.letzte = zeit;
        if zeit < FERTIG || self.szene.is_some() {
            return;
        }
        if zeit - self.kaninchen.2 > 9.0 {
            self.hopp(zeit);
        }
        let wuerfel = self.z();
        let b = &mut self.baer;
        if b.gerufen && !matches!(b.tut, Tut::Kuschelt) {
            b.gerufen = false;
            // Von hinten links führt der Weg ums Feuer herum.
            b.weg = match b.platz {
                1 => vec![BAERWEG[0], STREICHELN],
                2 => vec![BAERWEG[3], STREICHELN],
                _ => vec![STREICHELN],
            };
            b.platz = 3;
            (b.tut, b.seit) = (Tut::Laeuft, zeit);
        }
        match b.tut {
            Tut::Laeuft => {
                if let Some(&ziel) = b.weg.first() {
                    let d = minus(ziel, b.ort);
                    let l = laenge(d);
                    let schritt = 1.5 * dt;
                    let soll = (-d[0]).atan2(-d[2]);
                    b.dreh += winkel(soll - b.dreh) * (dt * 8.0).min(1.0);
                    if l <= schritt.max(0.02) {
                        b.ort = ziel;
                        b.weg.remove(0);
                    } else {
                        b.ort = std::array::from_fn(|i| b.ort[i] + d[i] / l * schritt);
                    }
                } else if b.ort == STREICHELN {
                    (b.tut, b.seit, b.bis) = (Tut::Kuschelt, zeit, zeit + 6.5);
                } else {
                    let (tut, dauer) = if wuerfel < 0.4 { (Tut::Sitzt, 9.0) } else if wuerfel < 0.75 { (Tut::Liegt, 14.0) } else { (Tut::Steht, 3.0) };
                    (b.tut, b.seit, b.bis) = (tut, zeit, zeit + dauer + wuerfel * 5.0);
                }
            }
            Tut::Kuschelt => {
                b.gerufen = false;
                b.dreh += winkel(-1.75 - b.dreh) * (dt * 6.0).min(1.0);
                let ort = b.ort;
                let alt = zeit - dt - b.seit;
                let neu = zeit - b.seit;
                if zeit >= b.bis {
                    b.weg = vec![BAERWEG[3]];
                    (b.tut, b.seit) = (Tut::Laeuft, zeit);
                } else if neu > 0.7 && (neu / 0.55).floor() > (alt / 0.55).floor() {
                    let (x, h, v) = (self.z() - 0.5, self.z(), self.z());
                    self.funken.push(Funke {
                        p: [ort[0] + x * 0.7, 0.75 + h * 0.3, ort[2] - 0.2],
                        v: [x * 0.4, 0.6 + v * 0.4, 0.0],
                        geboren: zeit,
                        leben: 1.1 + h * 0.5,
                        groesse: 0.14,
                        farbe: herz_farbe(),
                        schwere: 0.0,
                        herz: true,
                    });
                    if h > 0.7 {
                        ton("minecraft:entity.polar_bear.ambient_baby", 0.35, 1.2, 0);
                    }
                }
            }
            _ if zeit >= b.bis => {
                let n = BAERWEG.len();
                b.platz = if wuerfel < 0.5 { (b.platz + 1) % n } else { (b.platz + n - 1) % n };
                b.weg = vec![BAERWEG[b.platz]];
                (b.tut, b.seit) = (Tut::Laeuft, zeit);
            }
            _ => {}
        }
    }

    fn streue(&mut self, zeit: f32, p: P3, zahl: usize, kraft: f32, auf: f32, farbe: P3, leben: f32, schwere: f32) {
        if self.funken.len() > 500 {
            return;
        }
        for _ in 0..zahl {
            let w = self.z() * std::f32::consts::TAU;
            let k = kraft * (0.3 + 0.7 * self.z());
            let (h, l, g) = (self.z(), self.z(), self.z());
            self.funken.push(Funke {
                p,
                v: [w.cos() * k, auf * (0.4 + 0.6 * h), w.sin() * k],
                geboren: zeit,
                leben: leben * (0.5 + 0.5 * l),
                groesse: 0.05 + 0.05 * g,
                farbe,
                schwere,
                herz: false,
            });
        }
    }

    pub fn starte(&mut self, knopf: usize, jetzt: Instant) {
        self.flug = Some((knopf, jetzt));
        self.angefragt = false;
    }

    fn druecke(&mut self, ton: Ton<'_>, knopf: usize, jetzt: Instant) {
        if self.flug.is_none() {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            if knopf == 1 {
                ton("minecraft:block.snow.break", 1.0, 0.6, 6);
                ton("minecraft:block.deepslate.break", 0.9, 0.6, 9);
                ton("minecraft:entity.generic.explode", 0.25, 1.4, 10);
                ton("minecraft:block.snow.fall", 1.0, 0.7, 14);
            }
            self.starte(knopf, jetzt);
        }
    }

    /// Wo etwas Anklickbares zuletzt im Bild war.
    pub fn wo(&self, ding: Ding) -> Option<[f32; 2]> {
        self.ziele.iter().find(|z| z.0 == ding).map(|z| [z.1[0] + z.1[2] / 2.0, z.1[1] + z.1[3] / 2.0])
    }

    pub fn gehe(&mut self, seite: Seite, jetzt: Instant) {
        self.seite = seite;
        self.seite_seit = jetzt;
        self.flug = None;
        self.rueck = None;
        self.auswahl = false;
        self.angefragt = false;
        self.ziel = None;
        if seite == Seite::Skin {
            // Vielleicht liegt inzwischen etwas Neues im Ordner.
            skin::mit(skin::Skins::lies_ordner);
        }
        if seite == Seite::Himmel {
            self.gleitet = self.wahl as f32;
            fahrt::lade();
        }
    }

    /// Von der Serverauswahl zurück ins Lager: der Sturz läuft rückwärts.
    pub fn steige_auf(&mut self, ton: Ton<'_>, jetzt: Instant) {
        self.gehe(Seite::Lager, jetzt);
        self.rueck = Some(jetzt);
        ton("minecraft:block.snow.fall", 0.8, 1.2, 0);
        ton("minecraft:block.deepslate.place", 0.8, 0.8, 18);
        ton("minecraft:block.snow.place", 1.0, 0.8, 25);
    }

    /// Übernimmt den Skin, wenn das Konto geladen oder ein anderer gewählt wurde.
    pub fn hole_skin(&mut self) {
        let nr = skin::nummer();
        if nr == self.skin_nr {
            return;
        }
        self.skin_nr = nr;
        let Some(h) = skin::aktuell() else { return };
        if h.schmal != self.skin.1
            && let Some(m) = &mut self.modelle
        {
            m[0] = Some(spieler(h.schmal));
        }
        self.skin = (h.ort, h.schmal);
        self.maske = skin::maske();
    }

    pub fn lade_modelle_nur_spieler(&mut self) {
        if self.modelle.is_none() {
            self.modelle = Some([Some(spieler(self.skin.1)), None, None, None]);
            self.modelle_halb = true;
        }
    }

    /// Ein Klick in den Gesichts-Editor; `zieht` heißt, dass die Maus mit gedrückter Taste fährt.
    pub fn klick_gesicht(&mut self, ton: Ton<'_>, maus: [f32; 2], zieht: bool, jetzt: Instant) {
        let e = Editor::neu(self.groesse);
        if let Some((x, y)) = e.zelle(maus) {
            let alt = self.maske.feld;
            self.maske.feld[y * 8 + x] = self.pinsel;
            if self.spiegeln {
                self.maske.feld[y * 8 + 7 - x] = self.pinsel;
            }
            if self.maske.feld != alt {
                ton("minecraft:block.snow.place", 0.4, 1.5, 0);
            }
            return;
        }
        if zieht {
            return;
        }
        if let Some(i) = e.pinsel.iter().position(|r| drin(*r, maus)) {
            self.pinsel = PINSEL[i].0;
        } else if let Some(i) = e.farben.iter().position(|r| drin(*r, maus)) {
            self.maske.brauenfarbe = i;
        } else if let Some(i) = e.knoepfe.iter().position(|r| drin(*r, maus)) {
            match i {
                0 => self.spiegeln = !self.spiegeln,
                1 => self.probe = !self.probe,
                2 => self.maske = Maske::leer(),
                _ => {
                    skin::merke_maske(&self.maske);
                    self.gehe(Seite::Lager, jetzt);
                }
            }
        } else {
            return;
        }
        ton("minecraft:ui.button.click", 0.25, 1.0, 0);
    }

    /// Der Aufbau ist vorbei, alles steht.
    fn ueberspringe(&mut self) {
        self.beginn = self.beginn.checked_sub(Duration::from_secs(20)).unwrap_or(self.beginn);
        self.marken = u32::MAX;
    }

    /// Ein Klick auf die Szene (nicht auf einen Knopf).
    pub fn klick(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) {
        let zeit = self.zeit(jetzt);
        if zeit < FERTIG {
            // Wer nicht warten will, überspringt den Aufbau.
            self.ueberspringe();
            return;
        }
        if drin(skin_knopf(self.groesse), maus) {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            self.auswahl = !self.auswahl;
            return;
        }
        if std::mem::take(&mut self.auswahl)
            && let Some(n) = auswahl(self.groesse).iter().position(|r| drin(*r, maus))
        {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            self.gehe(if n == 0 { Seite::Skin } else { Seite::Gesicht }, jetzt);
            return;
        }
        if drin(self.konto_platz, maus) {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            self.gehe(Seite::Konto, jetzt);
            return;
        }
        if drin(werbung(self.groesse), maus) {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            self.oeffne = true;
            return;
        }
        let ding = self.ziele.iter().find(|z| drin(z.1, maus)).map(|z| z.0);
        match ding {
            Some(Ding::Feuer) => {
                self.glut = zeit;
                self.streue(zeit, [FEUER[0], 0.7, FEUER[2]], 45, 0.9, 4.5, rgb(0xFFB040), 1.4, 1.6);
                ton("minecraft:item.firecharge.use", 0.5, 0.8, 0);
                ton("minecraft:block.campfire.crackle", 1.0, 1.0, 4);
            }
            Some(Ding::Golem) => {
                let [x, y, z] = GOLEM;
                self.wurf = zeit;
                self.baelle.push(Ball {
                    von: [x, y + 1.4, z],
                    nach: [SPIELER[0], 1.1, SPIELER[2]],
                    start: zeit,
                    dauer: 0.75,
                    trifft_spieler: true,
                });
                ton("minecraft:entity.snow_golem.shoot", 0.7, 1.0, 0);
            }
            Some(Ding::Baer) => {
                // Es kommt gelaufen und lässt sich streicheln.
                self.baer.gerufen = true;
                self.huepfer[1] = zeit;
                ton("minecraft:entity.polar_bear.ambient_baby", 0.8, 1.0, 0);
            }
            Some(Ding::Kaninchen) => {
                self.hopp(zeit);
                ton("minecraft:entity.rabbit.jump", 0.8, 1.0, 0);
            }
            Some(Ding::Zelt) => {
                self.zelt_an = !self.zelt_an;
                let name = if self.zelt_an { "turn_on" } else { "turn_off" };
                ton(&format!("minecraft:block.copper_bulb.{name}"), 0.8, 1.0, 0);
            }
            Some(Ding::Fass) => {
                if self.raketen.len() < 6 {
                    let (a, b, n) = (self.z(), self.z(), (self.z() * 1000.0) as u32);
                    self.raketen.push((zeit, [FASS[0] - 5.0 * a, 6.6 + b * 1.2, 8.0], n));
                    self.gestaunt = zeit;
                    ton("minecraft:entity.firework_rocket.launch", 0.7, 1.0, 0);
                    ton("minecraft:entity.firework_rocket.blast", 0.8, 0.9 + a * 0.3, 22);
                    ton("minecraft:entity.firework_rocket.twinkle", 0.5, 1.0, 34);
                }
            }
            Some(Ding::Eisloch) => {
                self.fisch = zeit;
                self.gestaunt = zeit - 1.0;
                self.streue(zeit, EISLOCH, 24, 0.8, 3.2, rgb(0x9CC8F0), 0.9, 8.0);
                ton("minecraft:entity.fishing_bobber.splash", 0.5, 1.0, 0);
            }
            Some(Ding::Spieler) => {
                self.huepfer[0] = zeit;
                self.streue(zeit, SPIELER, 10, 1.2, 1.2, [0.9, 0.94, 1.0], 0.6, 5.0);
                ton("minecraft:block.snow.step", 0.8, 1.0, 0);
            }
            None => {
                if let Some((k, ziel)) = self.kamera.and_then(|k| Some((k, k.boden(maus)?))) {
                    let von = [k.ort[0] + 0.6, k.ort[1] - 0.8, k.ort[2] + 1.0];
                    let dauer = 0.25 + laenge(minus(ziel, von)) * 0.03;
                    self.baelle.push(Ball { von, nach: ziel, start: zeit, dauer, trifft_spieler: false });
                    ton("minecraft:entity.snowball.throw", 0.4, 0.9, 0);
                }
            }
        }
    }

    /// Zeichnet das ganze Menü für den Zeitpunkt `jetzt`.
    pub fn zeichne(
        &mut self,
        ton: Ton<'_>,
        text: &dyn Fn(usize) -> String,
        modell: Modelle<'_>,
        draw: &mut dyn DrawContext,
        maus: [f32; 2],
        jetzt: Instant,
    ) {
        self.hole_skin();
        if self.flaechen.is_empty() {
            self.flaechen = baue();
            self.beginn = jetzt;
        }
        if let Some(z) = self.frueh.take() {
            // Das Lager hat sich schon beim Laden aufgebaut; hier geht es nahtlos weiter.
            self.beginn = jetzt.checked_sub(Duration::from_secs_f32(z)).unwrap_or(jetzt);
        }
        if wahl::sofort() && self.zeit(jetzt) < FERTIG {
            self.ueberspringe();
        }
        if self.modelle.is_none() || self.modelle_halb {
            self.modelle_halb = false;
            let lade = |namen: &[&str]| namen.iter().find_map(|n| modell(&format!("minecraft:{n}#main")));
            self.modelle = Some([
                Some(spieler(self.skin.1)),
                lade(&["snow_golem"]),
                lade(&["polar_bear_baby", "polar_bear"]),
                lade(&["rabbit"]),
            ]);
        }
        let gr @ [w, h] = draw.size();
        self.groesse = gr;
        // War länger eine Welt offen, baut sich das Lager neu auf; nach einer Menüseite nicht.
        if let Some(vorher) = self.zuletzt
            && self.rueck.is_none()
        {
            let pause = (jetzt - vorher).as_secs_f32();
            if pause > 0.4 {
                self.flug = None;
                self.seite = Seite::Lager;
            }
            if pause > 45.0 {
                *self = Self {
                    flaechen: std::mem::take(&mut self.flaechen),
                    modelle: self.modelle.take(),
                    modelle_halb: self.modelle_halb,
                    zielname: self.zielname.take(),
                    skin: self.skin.clone(),
                    skin_nr: self.skin_nr,
                    maske: self.maske.clone(),
                    groesse: gr,
                    ..Self::neu(jetzt)
                };
            }
        }
        self.zuletzt = Some(jetzt);
        let zeit = self.zeit(jetzt);
        let l = layout(w, h);

        // Kamera: beim Aufbau senkt sie sich herab, bei einem Knopf fliegt sie los.
        // Die Kamera bleibt stehen, wo sie ist; dem Zeiger folgt nur der Kopf des Spielers.
        let mut k = anflug(gr, zeit, [0.0; 2]);
        let mut blende = ([0.01, 0.015, 0.05], 1.0 - weich(zeit / 0.7));
        let seit = |t: Instant| jetzt.saturating_duration_since(t).as_secs_f32();
        self.rueck = self.rueck.filter(|r| seit(*r) < AUFSTIEG);
        let film = match (self.rueck, self.flug) {
            (Some(r), _) => Some((1, 1.0 - seit(r) / AUFSTIEG, 0.0)),
            (None, f) => f.map(|(knopf, s)| (knopf, (seit(s) / FLUG).min(1.0), seit(s))),
        };
        if let Some((knopf, t, vorbei)) = film {
            if knopf == 0 {
                // Der Spieler rennt ins Zelt, die Kamera hinterher.
                let e = weich(t) * t;
                let nah = Kamera { ort: [ZELT[0] - 0.5, 1.15, ZELT[2] - 1.9], yaw: 5.0, pitch: 3.0, mitte: [w / 2.0, h / 2.0], ..k };
                k = k.misch(nah, e);
                blende = ([1.0, 0.62, 0.28], weich((t - 0.72) / 0.28));
            } else if knopf == 1 {
                // Der Boden bricht ein, der Spieler fällt, und die Kamera taucht hinterher.
                let e = weich((t - 0.06) / 0.42);
                let tief = welten::fall(t, 0.46) * 0.9;
                let ueber = Kamera { ort: [SPIELER[0] - 0.35, 3.9 - tief, SPIELER[2] - 2.6 + 1.2 * weich((t - 0.4) / 0.4)], yaw: 0.0, pitch: 58.0 + 14.0 * weich((t - 0.35) / 0.4), mitte: [w / 2.0, h / 2.0], ..k };
                k = k.misch(ueber, e);
                blende = ([0.02, 0.03, 0.06], weich((t - 0.84) / 0.16));
            }
            // Kam das Spiel der Bitte nicht nach, zurück ins Lager.
            if vorbei > FLUG + 2.0 {
                self.flug = None;
            }
        }
        // Für den Gesichts-Editor rückt die Kamera dicht vor die Figur.
        let nah = {
            let t = weich(jetzt.saturating_duration_since(self.seite_seit).as_secs_f32() / 0.8);
            match self.seite {
                Seite::Gesicht | Seite::Skin | Seite::Cape | Seite::Konto => t,
                _ if self.seite_war_gesicht => 1.0 - t,
                _ => 0.0,
            }
        };
        // Weich herum und wieder zurück.
        let schritt = self.zuletzt_bild.replace(jetzt).map_or(0.0, |z| jetzt.saturating_duration_since(z).as_secs_f32().min(0.1));
        let ziel = if self.seite == Seite::Cape { 1.0 } else { 0.0 };
        self.ruecken += (ziel - self.ruecken) * (schritt * 6.0).min(1.0);
        if (ziel - self.ruecken).abs() < 0.002 {
            self.ruecken = ziel;
        }
        self.seite_war_gesicht = matches!(self.seite, Seite::Gesicht | Seite::Skin | Seite::Cape | Seite::Konto) || self.seite_war_gesicht && nah > 0.0;
        if self.seite != Seite::Lager {
            self.ganz = self.seite != Seite::Gesicht;
        }
        if nah > 0.0 {
            let ziel = if self.ganz {
                Kamera { ort: [2.05, 1.62, -2.0], yaw: 7.0, pitch: 16.0, brennweite: h * 0.80, mitte: [w * 0.77, h * 0.50] }
            } else {
                Kamera { ort: [2.05, 1.46, -2.0], yaw: 7.0, pitch: 3.0, brennweite: h * 1.32, mitte: [w * 0.76, h * 0.55] }
            };
            k = k.misch(ziel, nah);
        }
        self.kamera = Some(k);
        self.szene = film.filter(|f| f.0 < 2).map(|(n, t, _)| (n, t));
        self.ereignisse(ton, zeit);
        self.leben(ton, zeit);

        self.lager_3d(draw, &k, zeit, maus);

        let drauf = l.knoepfe.iter().position(|r| drin(*r, maus));
        if self.seite == Seite::Gesicht {
            self.zeichne_editor(draw, gr, maus, nah);
        } else if self.seite == Seite::Skin {
            self.zeichne_skins(draw, maus, nah);
        } else if self.seite == Seite::Cape {
            self.zeichne_capes(draw, maus, nah);
        } else if self.seite == Seite::Konto {
            self.zeichne_konten(draw, maus, nah);
        } else if !self.verdeckt && self.rueck.is_none() && !matches!(self.flug, Some((0 | 1, _))) {
            let da = weich((zeit - KNOEPFE_DA) / 0.6);
            if da > 0.0 {
                menue(draw, gr, &l, drauf, text, da);
            }
            if da > 0.5
                && let Some(name) = skin::mit(|s| s.konto_name.clone())
                && let Some((p, _)) = k.bild([SPIELER[0] - 0.05, 1.95 + if zeit - self.huepfer[0] < 2.0 { 0.75 } else { 0.0 }, SPIELER[2] - 0.2])
            {
                let b = draw.text_width(&name);

                let (x, y) = ((p[0] - b / 2.0).round(), (p[1] - 8.0).round());
                draw.fill([x - 2.0, y - 2.0, b + 4.0, 12.0], argb([0.0; 3], 0.30 * da));
                draw.text(&name, [x, y], argb([1.0; 3], da), true);
            }
            let (sk, ak, yt) = (skin_knopf(gr), konto_knopf(&*draw), werbung(gr));
            let wahl = if self.auswahl { auswahl(gr).to_vec() } else { Vec::new() };
            if da > 0.0 {
                fahrt::knopf(draw, sk, "Skin", self.auswahl || drin(sk, maus), da);
                for (r, t) in wahl.iter().zip([tr("Ändern", "Change"), tr("Animieren", "Animate")]) {
                    fahrt::knopf(draw, *r, t, drin(*r, maus), da);
                }
                zeichne_konto_knopf(draw, ak, drin(ak, maus), da);
                zeichne_werbung(draw, yt, drin(yt, maus), da);
                self.konto_platz = ak;
            }
            if da >= 1.0 && drauf.is_none() && self.flug.is_none() && ![sk, ak, yt].iter().chain(&wahl).any(|r| drin(*r, maus)) {
                if let Some((ding, r)) = self.ziele.iter().find(|z| drin(z.1, maus)) {
                    draw.request_cursor(CursorShape::PointingHand);
                    let name = DINGE.iter().find(|d| d.0 == *ding).map_or("", |d| tr(d.1, d.2));
                    let b = draw.text_width(name);
                    let x = (r[0] + r[2] / 2.0 - b / 2.0).clamp(4.0, (w - b - 4.0).max(4.0)).floor();
                    let y = (r[1] - 14.0).max(4.0).floor();
                    glas::rund(draw, [x - 5.0, y - 3.0, b + 10.0, 14.0], 3.0, 0xA000_0000);
                    draw.text(name, [x, y], 0xFFFF_FFFF, false);
                }
            }
        }
        if blende.1 > 0.0 {
            draw.fill([0.0, 0.0, w, h], argb(blende.0, blende.1));
        }
    }

    /// Das Lager als Hintergrund für eine Frage des Spiels. `false`: lieber das normale Menü.
    pub fn zeichne_unterlage(&mut self, draw: &mut dyn DrawContext, jetzt: Instant) -> bool {
        if wahl::aus() || self.modelle.is_none() {
            return false;
        }
        if self.seite == Seite::Himmel {
            self.zeichne_server(draw, [-1.0; 2], jetzt);
        } else {
            self.verdeckt = true;
            self.zeichne(&|_, _, _, _| {}, &|_| String::new(), &|_| None, draw, [-1.0; 2], jetzt);
            self.verdeckt = false;
        }
        let [w, h] = draw.size();
        // Dunkler, damit man die Frage lesen kann.
        draw.fill([0.0, 0.0, w, h], argb([0.01, 0.02, 0.04], 0.55));
        true
    }

    /// Das erste Bild, während das Spiel noch lädt: das Lager baut sich schon auf. Danach geht
    /// [`Zustand::zeichne`] genau dort weiter. Gibt Balken und Schrift als Vierecke zurück.
    pub fn zeichne_frueh(&mut self, draw: &mut dyn DrawContext, jetzt: Instant) {
        if self.flaechen.is_empty() {
            self.flaechen = baue();
            self.beginn = jetzt;
        }
        // Vor der Landung des Spielers anhalten, sein Skin ist noch nicht da.
        let t = self.zeit(jetzt);
        let zeit = if wahl::sofort() { 2.6 } else if t < 2.2 { t } else { 2.2 + 0.4 * (1.0 - (-(t - 2.2) * 0.8).exp()) };
        self.frueh = Some(zeit);
        let k = anflug(draw.size(), zeit, [0.0; 2]);
        self.lager_3d(draw, &k, zeit, [0.0; 2]);
        let dunkel = 1.0 - weich(t / 0.7);
        if dunkel > 0.0 {
            let [w, h] = draw.size();
            draw.fill([0.0, 0.0, w, h], argb([0.01, 0.015, 0.05], dunkel));
        }
    }

    /// Das Lager in echtem 3D.
    fn lager_3d(&mut self, draw: &mut dyn DrawContext, k: &Kamera, zeit: f32, maus: [f32; 2]) {
        buehne::oeffne(*k);
        let glut = (1.0 - (zeit - self.glut) / 5.0).clamp(0.0, 1.0);
        let zunder = weich((zeit - ZUENDUNG) / 0.5);
        let flacker = 1.0 + (zeit * 9.0).sin() * 0.06 + (zeit * 23.0).sin() * 0.05 + (zeit * 5.3).cos() * 0.05;
        let feuer = zunder * flacker * (1.0 + 0.6 * glut);
        let laterne = if self.zelt_an { weich((zeit - 1.7) / 0.4) } else { 0.0 };
        buehne::mit(|b| {
            let bricht = self.szene.filter(|s| s.0 == 1).map(|s| s.1);
            if let Some(t) = bricht {
                welten::einsturz(b, t);
            }
            // Steht alles, wird die Landschaft nur noch aus dem Vorrat übernommen.
            let steht = zeit > STEHT && bricht.is_none();
            if steht && let Some(v) = &self.vorrat {
                b.uebernimm(v);
            }
            let fertig = steht && self.vorrat.is_some();
            let leuchtet = |f: &Flaeche| f.stoff.name.ends_with("glowstone");
            let lege = |b: &mut buehne::Buehne, f: &Flaeche| {
                // Wo der Boden einbricht, stehen schon die einzelnen Brocken.
                if zeit < f.start
                    || bricht.is_some() && f.mitte[1] < 0.35 && welten::loch(f.mitte[0].floor() as i32, f.mitte[2].floor() as i32).is_some()
                {
                    return;
                }
                let t = (zeit - f.start) / 0.55;
                let dy = if t < 1.0 { (1.0 - feder(t)) * f.fall } else { 0.0 };
                let bild = b.bild(f.stoff.name);
                let mut stoff = buehne::stoffart(f.stoff.name, f.stoff.loechrig);
                if leuchtet(f) {
                    stoff.glut *= laterne;
                }
                b.fest.push(buehne::Quad {
                    p: f.ecken.map(|e| [e[0], e[1] + dy, e[2]]),
                    n: f.normale,
                    uv: f.uv,
                    bild,
                    farbe: if f.stoff.name.ends_with("spruce_leaves") { [0.60, 1.0, 0.66] } else { f.stoff.ton },
                    alpha: 1.0,
                    stoff,
                });
            };
            if !fertig {
                self.flaechen.iter().filter(|f| !leuchtet(f)).for_each(|f| lege(b, f));
                if steht {
                    self.vorrat = Some(b.vorrat());
                }
            }
            // Die Laterne ändert ihre Helligkeit, sie kommt darum immer frisch dazu.
            self.flaechen.iter().filter(|f| leuchtet(f)).for_each(|f| lege(b, f));
            feuerstelle(b, zeit, zunder, glut);
            // Zwei runde Baumstämme zum Sitzen.
            let auf = |t: f32| (1.0 - feder((zeit - t) / 0.55)) * if zeit < t + 0.55 { 5.0 } else { 0.0 };
            if zeit > 1.35 {
                b.stamm([SPIELER[0] + 0.09, 0.17 + auf(1.35) - bricht.map_or(0.0, |t| welten::fall(t, 0.30)), SPIELER[2] + 0.15], 0.215, 1.75, [bricht.map_or(0.0, |t| (t - 0.30).max(0.0) * 1.4), std::f32::consts::FRAC_PI_2 + 0.62, 0.1], [1.0; 3]);
            }
            if zeit > 1.3 {
                b.stamm([-1.9, 0.19 + auf(1.3), 1.8], 0.21, 1.7, [0.0, 0.12, 0.3], [1.0; 3]);
            }
        });
        self.ziele.clear();
        self.feuerwerk(zeit);
        if self.modelle.is_some() {
            for f in self.figuren(zeit).into_iter().chain([(Ding::Feuer, FEUER, 1.0)]) {
                self.stelle_figur(k, zeit, maus, f);
            }
        }
        if let Some((p, s)) = k.bild([ZELT[0], 0.9, ZELT[2] - 0.6]) {
            self.ziele.push((Ding::Zelt, [p[0] - s * 1.9, p[1] - s * 1.9, s * 3.8, s * 2.8]));
        }
        for (d, p, r) in [(Ding::Fass, FASS, 0.6), (Ding::Eisloch, EISLOCH, 0.7)] {
            if let Some((q, s)) = k.bild(p) {
                self.ziele.push((d, [q[0] - s * r, q[1] - s * r, s * r * 2.0, s * r * 1.7]));
            }
        }
        self.ziele.sort_by_key(|z| DINGE.iter().position(|d| d.0 == z.0));
        self.teilchen(zeit, zunder);
        schnee(draw.size(), k, zeit);

        let mut l = buehne::Licht::nacht(zeit);
        let zittert = [(zeit * 13.0).sin() * 0.03, (zeit * 17.0).sin() * 0.03, (zeit * 11.0).cos() * 0.03];
        l.feuer = (
            [FEUER[0] + zittert[0], 0.80 + zittert[1], FEUER[2] + zittert[2]],
            0.20,
            [1.0, 0.33, 0.07].map(|v| v * 13.0 * feuer),
            28.0,
        );
        l.mond = ([-0.50, 0.60, -0.36], 0.16, [0.34, 0.46, 0.85].map(|v| v * 1.9), [0.0, 1.0, 7.0], 22.0);
        l.ambient = [0.085, 0.115, 0.215];
        l.nebel = ([0.020, 0.032, 0.075], 0.024);
        l.strahlen = 1.5;
        l.belichtung = 1.15;
        l.lampen.push(buehne::Lampe { ort: [ZELT[0], 0.75, ZELT[2] - 0.5], weite: 6.0, farbe: [1.0, 0.62, 0.26].map(|v| v * 3.0 * laterne) });
        for &(start, ziel, n) in &self.raketen {
            let t = zeit - start - 1.1;
            if (0.0..1.5).contains(&t) {
                l.lampen.push(buehne::Lampe { ort: ziel, weite: 26.0, farbe: rgb(RAKETENFARBEN[n as usize % 5]).map(|v| v * 60.0 * (-t * 3.0).exp()) });
            }
        }
        buehne::schliesse(draw, l);
    }

    /// Was zu festen Zeiten passiert: Töne und Funken beim Aufbau, Treffer von Schneebällen.
    fn ereignisse(&mut self, ton: Ton<'_>, zeit: f32) {
        for (i, t) in [0.15, 0.55, 0.95, 1.3].into_iter().enumerate() {
            if self.einmal(i as u32, zeit, t) {
                ton("minecraft:block.snow.place", 0.5, 0.7 + i as f32 * 0.15, 0);
            }
        }
        if self.einmal(5, zeit, ZUENDUNG) {
            self.streue(zeit, [FEUER[0], 0.6, FEUER[2]], 60, 1.4, 5.0, rgb(0xFFB040), 1.3, 2.5);
            ton("minecraft:item.flintandsteel.use", 0.8, 1.0, 0);
            ton("minecraft:item.firecharge.use", 0.4, 0.9, 2);
        }
        for (i, p) in [GOLEM, BAER, KANINCHEN[0]].into_iter().enumerate() {
            if self.einmal(6 + i as u32, zeit, TIERE_DA[i]) {
                self.streue(zeit, [p[0], 0.4, p[2]], 16, 1.3, 1.6, [0.92, 0.95, 1.0], 0.7, 3.0);
                ton("minecraft:entity.chicken.egg", 0.5, 0.8 + i as f32 * 0.2, 0);
            }
        }
        if self.einmal(10, zeit, LANDUNG) {
            self.streue(zeit, SPIELER, 44, 3.0, 2.2, [0.92, 0.95, 1.0], 0.9, 6.0);
            ton("minecraft:entity.player.small_fall", 0.8, 1.0, 0);
            ton("minecraft:block.snow.break", 1.0, 0.7, 0);
        }
        let (fertig, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.baelle).into_iter().partition(|b| zeit >= b.start + b.dauer);
        self.baelle = rest;
        for b in fertig {
            self.streue(zeit, b.nach, 18, 1.3, 1.8, [0.94, 0.97, 1.0], 0.6, 6.0);
            ton("minecraft:block.snow.hit", 0.8, 1.1, 0);
            if b.trifft_spieler {
                self.getroffen = zeit;
                ton("minecraft:entity.player.hurt_freeze", 0.4, 1.2, 0);
            }
        }
        self.funken.retain(|f| zeit < f.geboren + f.leben);
        self.raketen.retain(|r| zeit < r.0 + 4.0);
        // Ab und zu knistert das Feuer.
        if zeit > FERTIG && self.einmal(11, (zeit / 4.0).fract(), 0.5) {
            ton("minecraft:block.campfire.crackle", 0.6, 1.0, 0);
        } else if (zeit / 4.0).fract() < 0.5 && zeit > FERTIG {
            self.marken &= !(1 << 11);
        }
    }

    /// Tiere und Spieler: wer, Füße, Größe.
    fn figuren(&self, zeit: f32) -> Vec<(Ding, P3, f32)> {
        let sprung = |seit: f32, dauer: f32, hoch: f32| {
            let t = (zeit - seit) / dauer;
            if (0.0..1.0).contains(&t) { 4.0 * t * (1.0 - t) * hoch } else { 0.0 }
        };
        let mut v = Vec::new();
        for (i, ding) in [Ding::Golem, Ding::Baer, Ding::Kaninchen].into_iter().enumerate() {
            let g = feder((zeit - TIERE_DA[i]) / 0.4);
            if zeit < TIERE_DA[i] || g <= 0.01 {
                continue;
            }
            let p = match ding {
                Ding::Golem => GOLEM,
                Ding::Baer => [self.baer.ort[0], sprung(self.huepfer[1], 0.35, 0.22), self.baer.ort[2]],
                _ => {
                    let (von, nach, seit) = self.kaninchen;
                    let (t, luft) = hoppel(zeit - seit);
                    let (a, b) = (KANINCHEN[von], KANINCHEN[nach]);
                    let hopp = luft.map_or(0.0, |s| 4.0 * s * (1.0 - s) * 0.34);
                    [a[0] + (b[0] - a[0]) * t, hopp, a[2] + (b[2] - a[2]) * t]
                }
            };
            v.push((ding, p, g));
        }
        if zeit > LANDUNG - 0.75 {
            // Freier Fall bis zur Landung, danach nur noch Hüpfer.
            let t = (LANDUNG - zeit).max(0.0);
            let y = t * (6.0 + 9.0 * t) + sprung(self.huepfer[0] + 0.15, 0.5, 0.75) + sprung(LANDUNG, 0.25, 0.12);
            let ort = match self.szene {
                Some((0, t)) => {
                    // Erst über den Baumstamm, dann im Lauf ins Zelt.
                    let (p, _) = strecke(&INS_ZELT, (t - 0.1) / 0.75);
                    let s = ((t - 0.06) / 0.22).clamp(0.0, 1.0);
                    [p[0], 4.0 * s * (1.0 - s) * 0.75, p[2]]
                }
                Some((_, t)) => {
                    [SPIELER[0] - 0.3, -welten::fall(t, 0.27), SPIELER[2] - 0.45]
                }
                None => [SPIELER[0], y, SPIELER[2]],
            };
            v.push((Ding::Spieler, ort, 1.0));
        }
        v
    }

    /// Stellt eine Figur auf die Bühne und merkt sich, wo sie anzuklicken ist.
    fn stelle_figur(&mut self, k: &Kamera, zeit: f32, maus: [f32; 2], (ding, p, gross): (Ding, P3, f32)) {
        if ding == Ding::Feuer {
            if let Some((q, s)) = k.bild(p) {
                self.ziele.push((ding, [q[0] - s * 0.65, q[1] - s * 1.0, s * 1.3, s * 1.5]));
            }
            return;
        }
        let Some((fuss, s)) = k.bild(p) else { return };
        if s > 1500.0 {
            return;
        }
        let (hoch, breit) = masse(ding);
        // Wohin die Figur schauen muss, damit ihr Blick dem Mauszeiger folgt (Bogenmaß).
        let kopf = [fuss[0], fuss[1] - s * hoch * 0.8];
        let (zur_maus, hinab) = if ding == Ding::Spieler {
            (((maus[0] - kopf[0]) / (s * 4.0)).atan(), ((maus[1] - kopf[1]) / (s * 4.0)).atan())
        } else {
            // Die Tiere schauen sich von selbst um.
            let n = p[0] * 3.0;
            ((zeit * 0.37 + n).sin() * 0.7, (zeit * 0.53 + n).sin() * 0.12)
        };
        // Von der Seite gesehen ist die Kamera nicht genau vor der Figur.
        let auge = ((k.ort[0] - p[0]) / (p[2] - k.ort[2]).max(1.0)).atan();
        let nr = match ding {
            Ding::Spieler => 0,
            Ding::Golem => 1,
            Ding::Baer => 2,
            _ => 3,
        };
        let mut blaetter: Vec<Blatt> = Vec::new();
        let mut bilder: Vec<(String, P3)> = Vec::new();
        let skin = self.skin.0.clone();
        let (huepf, wurf) = (self.huepfer, self.wurf);
        let hase = self.kaninchen;
        let (tut, tut_seit, baer_dreh) = (self.baer.tut, self.baer.seit, self.baer.dreh);
        let krault = if tut == Tut::Kuschelt { weich((zeit - tut_seit) / 0.5) * (1.0 - weich((zeit - self.baer.bis + 0.6) / 0.5)) } else { 0.0 };
        let (getroffen, gestaunt, film) = (self.getroffen, self.gestaunt, self.szene);
        let mut kopflage = None;
        if let Some(m) = self.modelle.as_mut().and_then(|m| m[nr].as_mut()) {
            let dreh = match ding {
                Ding::Spieler => 0.62,
                Ding::Golem => -0.35,
                Ding::Baer => baer_dreh,
                _ => {
                    let (a, b) = (KANINCHEN[hase.0], KANINCHEN[hase.1]);
                    if hase.0 == hase.1 { -0.7 } else { (a[0] - b[0]).atan2(a[2] - b[2]) }
                }
            };
            // Auf der Cape-Seite dreht er den Rücken her.
            let ruecken = if ding == Ding::Spieler { self.ruecken } else { 0.0 };
            let dreh = dreh + 2.75 * ruecken;
            let blick = (-zur_maus - auge - dreh).clamp(-1.1, 1.1) * (1.0 - ruecken);
            let nick = hinab.clamp(-0.6, 0.7);
            let atem = (zeit * 1.7).sin();
            match ding {
                Ding::Spieler => {
                    // Sitzen am Feuer, die Hände zur Wärme gestreckt; bei einem Klick steht die
                    // Figur auf, dreht sich im Sprung, winkt und setzt sich wieder.
                    let t = zeit - huepf[0];
                    let auf = if (0.0..2.2).contains(&t) { weich(t / 0.25) * (1.0 - weich((t - 1.8) / 0.4)) } else { 0.0 };
                    // Ins Zelt rennt er; durch das Eis fällt er so, wie er sitzt.
                    let auf = match film {
                        Some((0, t)) => weich(t / 0.1).max(auf),
                        Some((_, t)) => auf * (1.0 - weich(t / 0.1)),
                        None => auf,
                    };
                    let sitz = weich((zeit - LANDUNG - 0.25) / 0.45) * (1.0 - auf);
                    let winkt = if (0.7..1.9).contains(&t) { weich((t - 0.7) / 0.2) * (1.0 - weich((t - 1.65) / 0.25)) } else { 0.0 };
                    let faellt = 1.0 - weich((zeit - LANDUNG + 0.05) / 0.15);
                    // Ein Treffer wirft ihn kurz zurück, dann schüttelt er sich.
                    let g = zeit - getroffen;
                    let ruck = if (0.0..1.2).contains(&g) { (-g * 4.0).exp() } else { 0.0 };
                    let schuettel = if (0.35..1.1).contains(&g) { (g * 26.0).sin() * 0.35 } else { 0.0 };
                    let staunt = gesicht::gefuehl(zeit, gestaunt + 0.2, 2.6);
                    // Beim Rennen schwingen Arme und Beine gegengleich.
                    let (rennt, steigt, takt) = match film {
                        Some((0, t)) => (weich((t - 0.08) / 0.1), 0.0, (t * FLUG * 15.0).sin()),
                        Some((_, t)) => (0.0, weich((t - 0.27) / 0.08), 0.0),
                        None => (0.0, 0.0, 0.0),
                    };
                    let streich = (zeit * 5.5).sin();
                    let frei = (1.0 - faellt) * (1.0 - rennt);
                    let hk = 1.0 - krault;
                    beuge(
                        m,
                        "head",
                        (nick * hk + 0.12 * sitz * hk + 0.52 * krault - 0.5 * staunt + 0.25 * steigt) * frei - 0.6 * ruck,
                        (blick * hk + 0.25 * krault) * frei + schuettel,
                        0.10 * krault + (zeit * 0.6).sin() * 0.03,
                    );
                    // Der ganze Oberkörper neigt sich über die Hüfte.
                    let neig = (-0.46 * hk + 0.36 * krault - 0.22 * ruck - 0.06 * staunt) * sitz + 0.28 * rennt + atem * 0.012;
                    let arm = |seite: f32| -2.6 * faellt.max(0.55 * steigt) + seite * 1.15 * takt * rennt;
                    beuge(m, "right_arm", -(0.60 + 0.02 * (zeit * 1.1).sin()) * sitz * hk - (0.95 + 0.16 * streich) * krault - 2.75 * winkt + arm(1.0), -0.22 * sitz * hk - 0.30 * krault, 0.02 + winkt * (0.32 * (t * 14.0).sin() - 0.25) - 0.45 * faellt.max(steigt));
                    beuge(m, "left_arm", (0.04 * hk - 0.45 * krault) * sitz + arm(-1.0), 0.0, -0.05 - 0.10 * sitz * hk + 0.45 * faellt.max(steigt));
                    beuge(m, "right_hand", -(0.35 * hk + 0.35 * krault) * sitz - 0.25 * winkt - 0.2 * krault * streich - 1.3 * rennt, 0.0, 0.0);
                    beuge(m, "left_hand", -0.42 * krault * sitz - 1.3 * rennt, 0.0, 0.0);
                    beuge(m, "right_leg", -1.25 * sitz - 0.3 * faellt - 1.0 * takt * rennt + 0.25 * steigt, 0.10 * sitz, 0.0);
                    beuge(m, "left_leg", -(0.85 + 0.03 * (zeit * 2.6).sin().max(0.0)) * sitz + 0.3 * faellt + 1.0 * takt * rennt - 0.35 * steigt, -0.12 * sitz, 0.0);
                    beuge(m, "right_foot", 1.27 * sitz + 0.4 * faellt + (0.55 + 0.75 * takt).max(0.0) * rennt + 0.3 * steigt, 0.0, 0.0);
                    beuge(m, "left_foot", 0.03 * sitz + 0.2 * faellt + (0.55 - 0.75 * takt).max(0.0) * rennt + 0.9 * steigt, 0.0, 0.0);
                    figuren::oberkoerper(m, neig);
                    let wirbel = std::f32::consts::TAU * weich((t - 0.15) / 0.5);
                    let mut dreh = dreh - 0.30 * krault + if t < 1.0 { wirbel } else { 0.0 };
                    let mut ort = p;
                    match film {
                        Some((0, t)) => {
                            let (_, d) = strecke(&INS_ZELT, (t - 0.1) / 0.75);
                            dreh += winkel((-d[0]).atan2(-d[2]) - dreh) * weich((t - 0.02) / 0.12);
                        }
                        Some((_, t)) => {
                            ort = [p[0], p[1] - 0.235, p[2] + 0.02];
                            // Der Stamm wackelt unter ihm, bevor das Eis bricht.
                            dreh += 0.05 * (t * 90.0).sin() * weich((t - 0.10) / 0.06) * (1.0 - weich((t - 0.26) / 0.05));
                            dreh += 2.5 * ((t - 0.30).max(0.0)).powi(2);
                        }
                        None => {
                            let vor = 0.42 * (1.0 - sitz);
                            ort = [p[0] - vor * 0.5, p[1] - 0.235 * sitz, p[2] - vor + 0.02 * sitz];
                        }
                    }
                    bilder.push((skin.clone(), [0.75, 0.7, 0.7]));
                    // Beim Sturz kippt er auf den Rücken.
                    let kipp = match film {
                        Some((1, t)) => -0.80 * weich((t - 0.30) / 0.36),
                        _ => 0.0,
                    };
                    let lage = Lage::figur(ort, dreh, 0.0, 0.9375)
                        .mal(Lage::schieben(0.0, 10.0, 0.0))
                        .mal(Lage::drehen(0, kipp))
                        .mal(Lage::schieben(0.0, -10.0, 0.0));
                    let (kopf, rumpf) = sammle_spieler(m, self.skin.1, lage, 0, &mut blaetter);
                    kopflage = kopf;
                    // Im Sitzen fällt der Stoff nach hinten über den Stamm; beim Rennen und Fallen weht er.
                    let hebt = 0.42 * sitz + 0.55 * rennt + 0.9 * faellt.max(steigt * 0.7);
                    figuren::ziehe_cape_an(rumpf.as_ref(), zeit, hebt, &mut bilder, &mut blaetter);
                }
                Ding::Golem => {
                    let t = zeit - wurf;
                    let holt = if (0.0..0.7).contains(&t) { (t / 0.7 * std::f32::consts::PI).sin() } else { 0.0 };
                    beuge(m, "head", nick * 0.6, blick, 0.0);
                    // Den Kopf verdeckt der Kürbis ganz.
                    if let Some(kopf) = figuren::teil(m, "head") {
                        kopf.skip_draw = true;
                    }
                    beuge(m, "upper_body", 0.0, blick * 0.25, 0.0);
                    beuge(m, "right_arm", 0.0, -1.1 * holt, 0.5 * holt + atem * 0.03);
                    beuge(m, "left_arm", 0.0, 0.0, atem * 0.03);
                    bilder.push(("minecraft:entity/snow_golem/snow_golem".into(), [0.93, 0.97, 0.98]));
                    bilder.push(("minecraft:block/carved_pumpkin".into(), [0.85, 0.5, 0.12]));
                    bilder.push(("minecraft:block/pumpkin_side".into(), [0.8, 0.45, 0.1]));
                    bilder.push(("minecraft:block/pumpkin_top".into(), [0.75, 0.45, 0.1]));
                    let mut haupt = None;
                    sammle(m, "", Lage::figur(p, dreh, 0.0, gross), 0, &mut blaetter, &mut |n, l| {
                        if n == "head" {
                            haupt = Some(l);
                        }
                    });
                    if let Some(l) = haupt {
                        wuerfel(l, [-5.0, -10.5, -5.0], [5.0, -0.5, 5.0], [1, 2, 3], &mut blaetter);
                    }
                }
                Ding::Baer => {
                    let seit = weich((zeit - tut_seit) / 0.4);
                    let ist = |t: Tut| if tut == t { seit } else { 0.0 };
                    let (sitzt, liegt) = (ist(Tut::Sitzt).max(ist(Tut::Kuschelt)), ist(Tut::Liegt));
                    let laeuft = if tut == Tut::Laeuft { 1.0 } else { 0.0 };
                    // Maße der Beine aus dem Modell, damit die Pfoten den Boden treffen.
                    let bein = |m: &mut ModelPart, n: &str| figuren::teil(m, n).map_or((18.0, 4.0), |t| (t.initial_pose().y, t.initial_pose().z));
                    let (vy, vz) = bein(m, "right_front_leg");
                    let lang = (24.0 - vy).clamp(3.0, 14.0) / 16.0;
                    let a = 0.40 * sitzt;
                    let runter = (vz.abs() / 16.0) * a.sin() + (lang - 0.12) * liegt;
                    let schritt = (zeit * 11.0).sin() * 0.65 * laeuft;
                    let schwaenzelt = if tut == Tut::Kuschelt { (zeit * 9.0).sin() * 0.05 } else { 0.0 };
                    let hoch = if tut == Tut::Kuschelt { -0.45 * seit } else { 0.0 };
                    let frei = 1.0 - laeuft;
                    beuge(m, "head", (nick * 0.7 * frei + 0.30 * sitzt + hoch + 0.25 * liegt) * 1.0, blick * 0.9 * frei, (zeit * 0.8).sin() * 0.06 + schwaenzelt);
                    beuge(m, "right_front_leg", a - 1.45 * liegt + schritt, 0.25 * liegt, 0.0);
                    beuge(m, "left_front_leg", a - 1.45 * liegt - schritt, -0.25 * liegt, 0.0);
                    beuge(m, "right_hind_leg", -1.15 * sitzt + 1.45 * liegt - schritt, 0.35 * sitzt, 0.0);
                    beuge(m, "left_hind_leg", -1.15 * sitzt + 1.45 * liegt + schritt, -0.35 * sitzt, 0.0);
                    bilder.push(("minecraft:entity/bear/polarbear_baby".into(), [0.93, 0.93, 0.9]));
                    let wippt = (zeit * 22.0).sin().abs() * 0.025 * laeuft + atem * 0.006;
                    let lage = Lage::figur([p[0], p[1] - runter + wippt, p[2]], dreh + schwaenzelt, a, gross);
                    sammle(m, "", lage, 0, &mut blaetter, &mut |_, _| {});
                }
                _ => {
                    let (weg, luft) = hoppel(zeit - hase.2);
                    let huepft = weg < 1.0;
                    // Abstoßen, strecken, landen; dazwischen kurz zusammenkauern.
                    let (hinten, vorne, neigt, kauert) = match luft {
                        Some(s) => {
                            let ab = weich(s / 0.22);
                            let an = weich((s - 0.55) / 0.40);
                            (1.15 * ab * (1.0 - an) - 0.75 * an, -1.05 * ab * (1.0 - an) + 0.45 * an, 0.42 * (s * std::f32::consts::PI).cos(), 0.0)
                        }
                        None if huepft => (-0.75, 0.45, 0.0, 1.0),
                        None => (0.0, 0.0, 0.0, 0.0),
                    };
                    for seite in ["left", "right"] {
                        let nach = if seite == "left" { 0.06 } else { -0.06 };
                        beuge(m, &format!("{seite}_hind_leg"), hinten + nach * hinten, 0.0, 0.0);
                        beuge(m, &format!("{seite}_haunch"), -0.45 * hinten, 0.0, 0.0);
                        beuge(m, &format!("{seite}_front_leg"), vorne + nach * vorne, 0.0, 0.0);
                        // Die Ohren wehen nach und zucken in Ruhe ab und zu.
                        let zuckt = if (zeit * 0.31 + nach * 40.0).fract() < 0.05 { (zeit * 40.0).sin() * 0.2 } else { 0.0 };
                        beuge(m, &format!("{seite}_ear"), if huepft { 0.5 * neigt + 0.25 } else { zuckt }, 0.0, 0.0);
                    }
                    let springt = neigt;
                    beuge(m, "head", nick * 0.4 * f32::from(u8::from(!huepft)) + 0.6 * neigt + (zeit * 7.0).sin() * 0.02, if huepft { 0.0 } else { blick * 0.7 }, 0.0);
                    let p = [p[0], p[1] - 0.04 * kauert, p[2]];
                    bilder.push(("minecraft:entity/rabbit/rabbit_white".into(), [0.95, 0.95, 0.95]));
                    sammle(m, "", Lage::figur(p, dreh, springt, gross), 0, &mut blaetter, &mut |_, _| {});
                }
            }
            // Das Gesicht: Grundstimmung, darüber was gerade passiert.
            let miene = {
                let schau = [((maus[0] - kopf[0]) / (s * 2.2)).clamp(-1.0, 1.0), ((maus[1] - kopf[1]) / (s * 2.2)).clamp(-1.0, 1.0)];
                let mut f = gesicht::leerlauf(zeit, schau);
                f = f.misch(f.staunt(), gesicht::gefuehl(zeit, gestaunt + 0.2, 2.2));
                f = f.misch(f.lacht(), gesicht::gefuehl(zeit, gestaunt + 2.4, 1.0));
                f = f.misch(f.selig(), krault);
                f = f.misch(f.lacht(), gesicht::gefuehl(zeit, huepf[0], 1.9));
                f = f.misch(f.grummelt(), gesicht::gefuehl(zeit, getroffen + 0.5, 1.3));
                f = f.misch(f.erschrickt(), gesicht::gefuehl(zeit, getroffen, 0.35));
                f = f.misch(f.staunt(), 1.0 - weich((zeit - LANDUNG - 0.1) / 0.3));
                f = f.misch(f.lacht(), if film.is_some() { 1.0 } else { 0.0 });
                if self.seite == Seite::Gesicht && self.probe {
                    // Im Editor führt die Figur alles der Reihe nach vor.
                    let t = zeit % 9.0;
                    for (i, m) in [f.lacht(), f.staunt(), f.grummelt(), f.selig()].into_iter().enumerate() {
                        f = f.misch(m, gesicht::gefuehl(t, i as f32 * 2.2 + 0.3, 1.2));
                    }
                }
                f
            };
            stelle(&blaetter, &bilder);
            if let Some(l) = &kopflage {
                gesicht::zeichne(k, l, &skin, &self.maske, &miene);
            }
            let oben = if ding == Ding::Spieler { 1.55 } else { hoch };
            self.ziele.push((ding, [fuss[0] - s * breit, fuss[1] - s * oben, s * breit * 2.0, s * oben]));
        }
    }

    /// Raketen und ihre Sterne, vor den Bäumen am Himmel.
    fn feuerwerk(&self, zeit: f32) {
        for &(start, ziel, n) in &self.raketen {
            let t = (zeit - start) / 1.1;
            if t < 1.0 {
                continue;
            }
            let t = (t - 1.0) * 1.1;
            let farbe = RAKETENFARBEN[n as usize % 5];
            let a = (1.0 - t / 2.4).clamp(0.0, 1.0);
            let blitz = (1.0 - t / 0.6).max(0.0);
            buehne::mit(|b| b.schein(ziel, 4.5, rgb(farbe), 1.6 * blitz));
            for i in 0..110u32 {
                let (u, v) = (zufall(n * 7 + i * 2) * 2.0 - 1.0, zufall(n * 5 + i * 2 + 1) * std::f32::consts::TAU);
                let r = (1.0 - u * u).sqrt();
                let weite = 3.4 * (1.0 - (-2.6 * t).exp()) * if i % 3 == 0 { 0.6 } else { 1.0 };
                let p = [
                    ziel[0] + r * v.cos() * weite,
                    ziel[1] + u * weite - 0.55 * t * t,
                    ziel[2] + r * v.sin() * weite,
                ];
                let f = if i % 3 == 0 { [1.0, 1.0, 0.9] } else { rgb(farbe) };
                let blink = if t > 1.2 { 0.5 + 0.5 * (zeit * 30.0 + i as f32).sin() } else { 1.0 };
                klotz(p, 0.10, argb(f, a * blink));
            }
        }
    }

    fn teilchen(&self, zeit: f32, zunder: f32) {
        // Funken, die immer aus dem Feuer steigen.
        for i in 0..22u32 {
            let t = (zeit * (0.35 + zufall(i) * 0.3) + zufall(i + 50)).fract();
            let w = zufall(i + 90) * 6.0 + zeit * 0.7;
            let p = [FEUER[0] + w.sin() * 0.35 * t + (zufall(i + 70) - 0.5) * 0.4, 0.6 + t * 3.2, FEUER[2] + w.cos() * 0.3 * t];
            klotz(p, 0.035, argb(rgb(0xFFA840), zunder * (1.0 - t)));
        }
        for f in &self.funken {
            let t = zeit - f.geboren;
            let mut p: P3 = std::array::from_fn(|i| f.p[i] + f.v[i] * t);
            p[1] = (p[1] - f.schwere * t * t / 2.0).max(0.03);
            let a = (1.0 - t / f.leben).clamp(0.0, 1.0);
            if f.herz {
                buehne::mit(|b| b.muster(p, f.groesse * 0.22, &[".#.#.", "#####", "#####", ".###.", "..#.."], f.farbe, a.sqrt(), 2.2));
            } else {
                klotz(p, f.groesse, argb(f.farbe, a));
            }
        }
        for b in &self.baelle {
            let t = ((zeit - b.start) / b.dauer).clamp(0.0, 1.0);
            let mut p: P3 = std::array::from_fn(|i| b.von[i] + (b.nach[i] - b.von[i]) * t);
            p[1] += 4.0 * t * (1.0 - t) * 0.9;
            klotz(p, 0.17, argb([0.95, 0.98, 1.0], 1.0));
        }
        for &(start, ziel, _) in &self.raketen {
            let t = (zeit - start) / 1.1;
            if t < 1.0 {
                for i in 0..9 {
                    let u = (t - i as f32 * 0.025).max(0.0);
                    let p: P3 = std::array::from_fn(|a| FASS[a] + (ziel[a] - FASS[a]) * u * if a == 1 { 1.0 } else { u });
                    klotz(p, 0.09, argb(rgb(0xFFE0A0), 1.0 - i as f32 / 9.0));
                }
            }
        }
        // Der Kabeljau springt aus dem Eisloch und wieder hinein.
        let t = (zeit - self.fisch) / 1.0;
        if (0.0..1.0).contains(&t) {
            let p = [EISLOCH[0] - 0.3 + t * 0.6, 4.0 * t * (1.0 - t) * 1.9, EISLOCH[2]];
            buehne::mit(|b| {
                let bild = b.bild("minecraft:item/cod");
                let ecke = |a: f32| [p[0] + (a - t * 7.0).cos() * 0.42, p[1] - (a - t * 7.0).sin() * 0.42, p[2]];
                b.fest.push(buehne::Quad {
                    p: [3.93, 5.50, 0.785, 2.356].map(ecke),
                    n: [0.0, 0.0, -1.0],
                    uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    bild,
                    farbe: [1.0; 3],
                    alpha: 1.0,
                    stoff: buehne::stoffart("cod", true),
                });
            });
        }
    }
}

const RAKETENFARBEN: [u32; 5] = [0xFF5060, 0x60E0FF, 0xFFD050, 0x80FF90, 0xE080FF];

/// Das Lagerfeuer: ein Steinkreis, aufgestellte Scheite über der Glut, mehrere Flammen und Rauch.
fn feuerstelle(b: &mut buehne::Buehne, zeit: f32, zunder: f32, glut: f32) {
    let [x, _, z] = FEUER;
    let da = |t: f32| {
        let t = (zeit - t) / 0.5;
        if t < 1.0 { (1.0 - feder(t.max(0.0))) * 3.0 } else { 0.0 }
    };
    if zeit > 0.9 {
        for i in 0..11u32 {
            let r = |n: u32| zufall(i * 5 + n + 640);
            let w = i as f32 / 11.0 * std::f32::consts::TAU + r(0) * 0.12;
            let g = 0.105 + r(1) * 0.045;
            let bild = if i % 3 == 0 { "minecraft:block/mossy_cobblestone" } else { "minecraft:block/cobblestone" };
            b.quader([x + w.cos() * 0.66, g * 0.75 + da(0.9 + i as f32 * 0.03), z + w.sin() * 0.66], [g * 1.15, g, g], [0.2 * (r(2) - 0.5), -w + r(3) * 0.5, 0.3 * (r(4) - 0.5)], [bild; 3], [0.95; 3], None);
        }
        // Glutbett.
        let m = "minecraft:block/magma";
        let heiss = buehne::Stoffart { glut: zunder * (2.2 + 1.5 * glut + 0.5 * (zeit * 3.0).sin()), rau: 0.9, art: buehne::FEST, extra: buehne::OHNE_SCHATTEN };
        for i in 0..7u32 {
            let r = |n: u32| zufall(i * 5 + n + 760);
            let (w, d) = (r(0) * std::f32::consts::TAU, r(1) * 0.34);
            b.quader([x + w.cos() * d, 0.05 + r(2) * 0.05, z + w.sin() * d], [0.13, 0.06, 0.12], [r(3) * 0.4, r(4) * 3.0, 0.0], [m; 3], [1.0; 3], Some(heiss));
        }
    }
    if zeit > 1.05 {
        // Sechs Scheite lehnen aneinander wie ein kleines Zelt.
        let (rinde, holz) = ("minecraft:block/spruce_log", "minecraft:block/stripped_spruce_log");
        for i in 0..6u32 {
            let r = |n: u32| zufall(i * 5 + n + 820);
            let w = i as f32 / 6.0 * std::f32::consts::TAU + 0.3 + r(0) * 0.25;
            let (neig, lang) = (0.60 + r(1) * 0.10, 0.40 + r(2) * 0.05);
            let weg = 0.27;
            b.quader(
                [x + w.sin() * weg, lang * neig.cos() * 0.97 + da(1.05 + i as f32 * 0.04), z + w.cos() * weg],
                [0.075, lang, 0.075],
                [-neig, w, 0.0],
                [holz, if i % 3 == 2 { holz } else { rinde }, holz],
                [0.85; 3],
                None,
            );
        }
    }
    if zunder > 0.02 {
        let kraft = zunder * (1.0 + 0.35 * glut);
        for i in 0..8u32 {
            let r = |n: u32| zufall(i * 5 + n + 900);
            let w = i as f32 * 0.898 + 0.4;
            let d = if i == 0 { 0.0 } else { 0.24 };
            let hoch = (if i == 0 { 1.40 } else { 0.72 + r(0) * 0.42 }) * kraft * (1.0 + 0.07 * (zeit * (7.0 + r(1) * 5.0)).sin());
            let breit = (if i == 0 { 1.00 } else { 0.54 }) * (0.8 + 0.2 * kraft);
            b.tafel(
                [x + w.cos() * d, 0.12 + hoch / 2.0, z + w.sin() * d],
                breit,
                hoch,
                [1.0; 3],
                1.0,
                buehne::Stoffart { glut: 1.0, rau: 1.0, art: buehne::FLAMME, extra: r(2) + i as f32 },
            );
        }
        b.schein([x, 0.65, z], 1.5, [1.0, 0.42, 0.12], 0.30 * kraft);
        for i in 0..7u32 {
            let t = (zeit * 0.16 + i as f32 / 7.0).fract();
            let p = [x + (t * 5.0 + i as f32).sin() * 0.22 + t * t * 1.1, 1.2 + t * 3.6, z + (t * 4.0 + i as f32 * 2.0).cos() * 0.2];
            let g = 0.35 + t * 1.5;
            b.tafel(p, g, g, [0.30, 0.27, 0.27], zunder * 0.13 * (t * 5.0).min(1.0) * (1.0 - t), buehne::Stoffart { glut: 0.35, rau: 1.0, art: buehne::RAUCH, extra: i as f32 * 0.37 });
        }
    }
}

/// Drei Hopser des Kaninchens, `t` Sekunden nach dem Start: wie weit es auf dem Weg ist (0 bis 1),
/// und in der Luft der Anteil des Sprungs; am Boden nichts.
fn hoppel(t: f32) -> (f32, Option<f32>) {
    const HOPSER: f32 = 3.0;
    let n = (t / 0.46).max(0.0);
    if n >= HOPSER {
        return (1.0, None);
    }
    let s = (n.fract() - 0.24) / 0.76;
    ((n.floor() + s.max(0.0)) / HOPSER, (s > 0.0).then_some(s))
}

/// Die Kamera schwebt beim Aufbau herab und kommt dann zur Ruhe.
fn anflug(gr: [f32; 2], zeit: f32, rel: [f32; 2]) -> Kamera {
    let k = ruhe(gr, zeit, rel);
    Kamera { ort: [k.ort[0] - 6.0, k.ort[1] + 4.0, k.ort[2] - 2.5], yaw: k.yaw + 32.0, pitch: 22.0, ..k }.misch(k, weich(zeit / 3.2))
}

/// Höhe und halbe Breite eines Wesens in Blöcken, für Schatten und zum Anklicken.
fn masse(ding: Ding) -> (f32, f32) {
    match ding {
        Ding::Golem => (1.9, 0.5),
        Ding::Baer => (0.75, 0.5),
        Ding::Kaninchen => (0.5, 0.28),
        _ => (1.5, 0.42),
    }
}

fn himmel(draw: &mut dyn DrawContext, [w, h]: [f32; 2], k: &Kamera, zeit: f32, horizont: f32) {
    let oben = rgb(0x050816);
    let unten = rgb(0x1B2A58);
    draw.fill([0.0, 0.0, w, h], argb(oben, 1.0));
    let start = horizont - h * 0.95;
    draw.fill_gradient([0.0, start, w, h * 0.95], argb(oben, 1.0), argb(unten, 1.0));
    draw.fill([0.0, horizont, w, (h - horizont).max(0.0)], argb(unten, 1.0));
    // Himmelsdinge hängen an der Blickrichtung, nicht am Ort.
    let hx = -k.yaw.to_radians() * k.brennweite;
    for i in 0..150u32 {
        let x = (zufall(i * 3) * w * 1.1 - w * 0.05 + hx).rem_euclid(w);
        let y = horizont - (0.06 + zufall(i * 3 + 1) * 1.5) * h;
        let funkel = 0.55 + 0.45 * (zeit * (0.6 + zufall(i * 3 + 2) * 2.0) + i as f32).sin();
        let s = if i % 11 == 0 { 1.5 } else { 0.8 };
        draw.fill([x, y, s, s], argb([0.95, 0.96, 1.0], funkel * 0.9));
    }
    // Nordlichter: drei wehende Vorhänge.
    for (n, farbe, spitze, tief, hoch) in
        [(0, 0x35E8A0, 0x3060C0, 0.22, 0.30), (1, 0x50F0C8, 0x8040D0, 0.30, 0.34), (2, 0x30C8B0, 0xA040B0, 0.16, 0.24)]
    {
        const N: usize = 56;
        let ph = n as f32 * 2.1;
        let punkte: Vec<_> = (0..=N)
            .map(|i| {
                let u = i as f32 / N as f32;
                let y = horizont - h * (tief + 0.05 * (u * 5.0 + zeit * 0.13 + ph).sin() + 0.025 * (u * 13.0 - zeit * 0.21 + ph).sin());
                let a = 0.30 * (0.5 + 0.5 * (u * 9.0 + zeit * 0.35 + ph * 2.0).sin()) * (0.6 + 0.4 * (u * 31.0 - zeit * 0.9 + ph).sin());
                (u * w, y, a * (u * std::f32::consts::PI).sin().powf(0.4))
            })
            .collect();
        let mut d = Vec::with_capacity(N * 4);
        for p in punkte.windows(2) {
            let ecke = |(x, y, a): (f32, f32, f32), stufe: usize| match stufe {
                0 => GuiVertex { pos: [x, y + h * 0.03], argb: argb(rgb(farbe), 0.0) },
                1 => GuiVertex { pos: [x, y], argb: argb(rgb(farbe), a) },
                _ => GuiVertex { pos: [x, y - h * hoch], argb: argb(rgb(spitze), 0.0) },
            };
            for s in 0..2 {
                d.push([ecke(p[0], s), ecke(p[1], s), ecke(p[1], s + 1)]);
                d.push([ecke(p[0], s), ecke(p[1], s + 1), ecke(p[0], s + 1)]);
            }
        }
        draw.triangles(&d);
    }
    // Eine ferne Bergkette mit Schnee.
    let berg = |x: f32, s: f32| h * s * (0.55 + 0.25 * (x * 0.011).sin() + 0.2 * (x * 0.027 + 1.0).sin()).max(0.1);
    for (farbe, s, v) in [(0x16224A, 0.20, 0.0), (0x121B3C, 0.14, 300.0)] {
        let n = 48;
        let mut d = Vec::with_capacity(n * 2);
        for i in 0..n {
            let e = |j: usize, auf: bool| {
                let x = j as f32 / n as f32 * w;
                GuiVertex { pos: [x, horizont + 4.0 - if auf { berg(x - hx + v, s) } else { -20.0 }], argb: argb(rgb(farbe), 1.0) }
            };
            d.push([e(i, false), e(i + 1, false), e(i + 1, true)]);
            d.push([e(i, false), e(i + 1, true), e(i, true)]);
        }
        draw.triangles(&d);
    }
}

/// Ein weicher Lichtkreis.
fn lichtkreis(draw: &mut dyn DrawContext, [x, y]: [f32; 2], r: f32, farbe: P3, staerke: f32) {
    if staerke <= 0.0 {
        return;
    }
    const ECKEN: usize = 28;
    // Zwei Ringe, damit der Schein zur Mitte hin steiler wird.
    let v = |i: usize, f: f32, a: f32| {
        let w = i as f32 / ECKEN as f32 * std::f32::consts::TAU;
        GuiVertex { pos: [x + w.cos() * r * f, y + w.sin() * r * f], argb: argb(farbe, a) }
    };
    let mut d = Vec::with_capacity(ECKEN * 3);
    for i in 0..ECKEN {
        let (a, b, c, e) = (v(i, 0.45, staerke * 0.4), v(i + 1, 0.45, staerke * 0.4), v(i, 1.0, 0.0), v(i + 1, 1.0, 0.0));
        d.push([v(0, 0.0, staerke), a, b]);
        d.push([a, c, e]);
        d.push([a, e, b]);
    }
    draw.triangles(&d);
}

/// Ein kleines Quadrat an einem Ort der Szene.
fn klotz(p: P3, groesse: f32, farbe: u32) {
    let c = rgb(farbe & 0xFF_FFFF);
    // Warme Farben sind Funken und leuchten, alles andere ist Schnee und Licht darauf.
    let glut = if c[0] > 0.9 && c[2] < 0.75 { 7.0 } else if c.iter().all(|v| *v > 0.8) { 0.55 } else { 5.0 };
    buehne::mit(|b| b.klotz(p, groesse * 0.8, c, (farbe >> 24) as f32 / 255.0, glut));
}

fn schnee([w, h]: [f32; 2], k: &Kamera, zeit: f32) {
    for i in 0..190u32 {
        let r = |n: u32| zufall(i * 5 + n + 4000);
        let z = -5.5 + r(0) * 17.0;
        let weite = 1.15 * (z + 8.0) + 1.0;
        let y = 9.0 - (r(1) * 9.0 + zeit * (0.55 + r(2) * 0.5)).rem_euclid(9.0);
        let x = (r(3) * 2.0 - 1.0) * weite + (zeit * 0.7 + r(4) * 9.0).sin() * 0.35 + (9.0 - y) * 0.12;
        if let Some(([px, py], _)) = k.bild([x, y, z])
            && px > 0.0 && px < w && py > 0.0 && py < h
        {
            klotz([x, y, z], 0.045, argb([0.86, 0.91, 1.0], 0.75 * (y * 2.0).min(1.0)));
        }
    }
}

/// Logo, Knöpfe und Hinweise; `da` schiebt sie beim Aufbau herein.
fn menue(draw: &mut dyn DrawContext, [w, h]: [f32; 2], l: &Layout, drauf: Option<usize>, text: &dyn Fn(usize) -> String, da: f32) {
    let schub = |i: usize| ((1.0 - weich(da * 1.6 - i as f32 * 0.12)) * -(l.logo[0] + l.logo[2] + 8.0)).round();
    let [x, y, b, hh] = l.logo;
    let x = x + schub(0);
    let logo = draw.sprite_quad(
        "minecraft:gui/title/minecraft",
        [[x, y], [x + b, y], [x + b, y + hh], [x, y + hh]],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 0.6875], [0.0, 0.6875]],
        None,
    );
    if !logo {
        draw.text_scaled("MINECRAFT", [x, y], 0xFFFF_FFFF, true, b / draw.text_width("MINECRAFT").max(1.0));
    }
    for (i, r) in l.knoepfe.into_iter().enumerate() {
        let hell = drauf == Some(i);
        let [x, y, b, hh] = [r[0] + schub(i + 1), r[1], r[2], r[3]];
        let platz = [x, y, b, hh];
        let a = glas::flaeche(draw, platz, hell, 1.0);
        glas::mitte(draw, &text(i), platz, glas::schrift(a, 1.0));
        if da >= 1.0 {
            draw.focus_target(r, ());
        }
        if hell {
            draw.request_cursor(CursorShape::PointingHand);
        }
    }
    draw.text(tr("F8: normales Menü", "F8: classic menu"), [2.0, h - 10.0], argb([1.0; 3], 0.5 * da), true);
    let hinweis = "Not affiliated with Mojang or Microsoft";
    let breite = draw.text_width(hinweis);
    draw.text(hinweis, [w - breite - 2.0, h - 10.0], argb([1.0; 3], 0.8 * da), true);
}

/// Der kleine Knopf unter der Figur; er klappt [`auswahl`] auf.
fn skin_knopf([w, h]: [f32; 2]) -> [f32; 4] {
    [(w * 0.64).min(w - 112.0).floor() + 14.0, h - 28.0, 80.0, 16.0]
}
/// Skin wechseln oder das Gesicht zum Leben bringen, übereinander über dem Knopf.
fn auswahl(gr: [f32; 2]) -> [[f32; 4]; 2] {
    let [x, y, b, h] = skin_knopf(gr);
    [[x, y - 38.0, b, h], [x, y - 19.0, b, h]]
}

/// Oben links: das eigene Gesicht und daneben „Account“.
fn konto_knopf(draw: &dyn DrawContext) -> [f32; 4] {
    [6.0, 6.0, draw.text_width("Account") + 36.0, 22.0]
}
fn zeichne_konto_knopf(draw: &mut dyn DrawContext, r @ [x, y, ..]: [f32; 4], hell: bool, da: f32) {
    let a = glas::flaeche(draw, r, hell, da);
    match skin::mit(|s| s.konto.clone()).or_else(skin::aktuell) {
        Some(haut) => skinseite::kopf(draw, &haut, [x + 6.0, y + 3.0], 2.0, da),
        None => draw.fill([x + 6.0, y + 3.0, 16.0, 16.0], argb([0.35, 0.40, 0.50], da)),
    }
    draw.text("Account", [x + 28.0, y + 7.0], glas::schrift(a, da), false);
    if da > 0.5 {
        draw.focus_target(r, ());
    }
    if hell {
        draw.request_cursor(CursorShape::PointingHand);
    }
}

const KANAL: &str = "https://www.youtube.com/@Gepandaorginal";
/// Das Kanalbild als Textur; angelegt wird sie in `mixins/abschluss.rs`.
pub const KANALBILD: &str = "better_menu:panda";

/// Die kleine Karte für den Kanal, rechts unten. Auf schmalen Fenstern bleibt nur das Bild.
fn werbung([w, h]: [f32; 2]) -> [f32; 4] {
    let b = if w < 620.0 { 30.0 } else { 112.0 };
    [w - b - 6.0, h - 46.0, b, 30.0]
}
fn zeichne_werbung(draw: &mut dyn DrawContext, r @ [x, y, b, h]: [f32; 4], hell: bool, da: f32) {
    let a = glas::flaeche(draw, r, hell, da);
    let (l, o) = (x + 3.0, y + (h - 25.0) / 2.0);
    let bild = [[l, o], [l + 25.0, o], [l + 25.0, o + 25.0], [l, o + 25.0]];
    let _ = draw.sprite_quad(KANALBILD, bild, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Some(argb([1.0; 3], da)));
    if b > 60.0 {
        draw.text("GePanda", [x + 33.0, y + 5.0], glas::schrift(a, da), false);
        draw.text(tr("auf YouTube", "on YouTube"), [x + 33.0, y + 16.0], argb(rgb(if a > 0.45 { 0xC02A22 } else { 0xFF8A80 }), da), false);
    }
    if da > 0.5 {
        draw.focus_target(r, ());
    }
    if hell {
        draw.request_cursor(CursorShape::PointingHand);
    }
}

/// Pinsel des Editors mit Namen und Farbe der Markierung.
const PINSEL: [(u8, &str, &str, u32); 5] = [
    (gesicht::AUGE, "Auge", "Eye", 0x58B8FF),
    (gesicht::PUPILLE, "Pupille", "Pupil", 0x40F0A0),
    (gesicht::BRAUE, "Braue", "Brow", 0xFFB040),
    (gesicht::MUND, "Mund", "Mouth", 0xFF6078),
    (0, "Radierer", "Eraser", 0x9098A8),
];

/// Wo im Editor was liegt.
struct Editor {
    raster: [f32; 4],
    pinsel: [[f32; 4]; 5],
    farben: [[f32; 4]; 5],
    /// Spiegeln, Vorführen, Leeren, Fertig.
    knoepfe: [[f32; 4]; 4],
}
impl Editor {
    fn neu([w, h]: [f32; 2]) -> Self {
        let platz = (w * 0.56).min(430.0);
        let x = (w * 0.04).floor().max(6.0);
        let g = ((h - 92.0).min(platz - 100.0) / 8.0).floor().max(8.0);
        let raster = [x, 40.0, g * 8.0, g * 8.0];
        let rx = x + g * 8.0 + 10.0;
        let rb = 92.0f32.min(w - rx - 4.0);
        let schritt = ((g * 8.0 - 18.0 * 5.0) / 10.0).clamp(1.0, 5.0) + 16.0;
        let pinsel = std::array::from_fn(|i| [rx, 40.0 + i as f32 * schritt, rb, 16.0]);
        let fy = 40.0 + 5.0 * schritt + 12.0;
        let farben = std::array::from_fn(|i| [rx + i as f32 * (rb / 5.0), fy, rb / 5.0 - 2.0, 14.0]);
        let y = h - 38.0;
        let b = ((rx + rb - x + 4.0) / 4.0 - 4.0).floor();
        let knoepfe = std::array::from_fn(|i| [x + i as f32 * (b + 4.0), y, b, 18.0]);
        Self { raster, pinsel, farben, knoepfe }
    }
    fn zelle(&self, maus: [f32; 2]) -> Option<(usize, usize)> {
        let [x, y, b, _] = self.raster;
        drin(self.raster, maus).then(|| (((maus[0] - x) / b * 8.0) as usize, ((maus[1] - y) / b * 8.0) as usize)).map(|(a, b)| (a.min(7), b.min(7)))
    }
}

impl Zustand {
    fn zeichne_editor(&self, draw: &mut dyn DrawContext, [w, h]: [f32; 2], maus: [f32; 2], da: f32) {
        let e = Editor::neu([w, h]);
        let rechts = e.pinsel[0][0] + e.pinsel[0][2] + 10.0;
        crate::glas::seite(draw, rechts, h, da);
        let x = e.raster[0];
        draw.text(tr("Gesicht animieren", "Animate face"), [x, 10.0], argb([1.0; 3], da), true);
        draw.text(tr("Wähle rechts ein Teil und male es ins Gesicht.", "Pick a part on the right and paint it."), [x, 23.0], argb(rgb(crate::glas::GRAU), da), true);
        let [rx, ry, rb, _] = e.raster;
        let g = rb / 8.0;
        draw.fill([rx - 2.0, ry - 2.0, rb + 4.0, rb + 4.0], argb([1.0; 3], 0.30 * da));
        let drauf = e.zelle(maus);
        for i in 0..64usize {
            let (c, r) = (i % 8, i / 8);
            let (px, py) = (rx + c as f32 * g, ry + r as f32 * g);
            let q = [[px, py], [px + g, py], [px + g, py + g], [px, py + g]];
            let mut gemalt = true;
            for spalte in [8, 40] {
                let u = |t: f32| ((spalte + c) as f32 + t) / 64.0;
                let v = |t: f32| ((8 + r) as f32 + t) / 64.0;
                gemalt &= draw.sprite_quad(&self.skin.0, q, [[u(0.05), v(0.05)], [u(0.95), v(0.05)], [u(0.95), v(0.95)], [u(0.05), v(0.95)]], Some(argb([1.0; 3], da)));
            }
            if !gemalt {
                draw.fill([px, py, g, g], argb([0.6, 0.6, 0.64], da));
            }
            draw.fill([px, py, g, 1.0], argb([0.0; 3], 0.35 * da));
            draw.fill([px, py, 1.0, g], argb([0.0; 3], 0.35 * da));
            let art = self.maske.feld[i];
            if let Some((_, de, en, farbe)) = PINSEL.iter().find(|p| p.0 == art && art != 0) {
                draw.fill([px + 1.0, py + 1.0, g - 1.0, g - 1.0], argb(rgb(*farbe), 0.38 * da));
                for r in [[px + 1.0, py + 1.0, g - 1.0, 2.0], [px + 1.0, py + g - 2.0, g - 1.0, 2.0], [px + 1.0, py + 1.0, 2.0, g - 1.0], [px + g - 2.0, py + 1.0, 2.0, g - 1.0]] {
                    draw.fill(r, argb(rgb(*farbe), da));
                }
                if g >= 18.0 {
                    draw.text(&tr(de, en)[..1], [px + 5.0, py + 5.0], argb([1.0; 3], da), true);
                }
            }
            let gespiegelt = self.spiegeln && drauf.is_some_and(|d| d == (7 - c, r));
            if drauf == Some((c, r)) || gespiegelt {
                draw.fill([px + 1.0, py + 1.0, g - 1.0, g - 1.0], argb([1.0; 3], 0.30 * da));
                draw.request_cursor(CursorShape::PointingHand);
            }
        }
        for (r, (art, de, en, farbe)) in e.pinsel.into_iter().zip(PINSEL) {
            fahrt::knopf(draw, r, tr(de, en), drin(r, maus) || self.pinsel == art, da);
            draw.fill([r[0] + 5.0, r[1] + 4.0, 8.0, 8.0], argb(rgb(farbe), da));
        }
        let [fx, fy, ..] = e.farben[0];
        draw.text(tr("Farbe der Brauen", "Brow colour"), [fx, fy - 10.0], argb(rgb(crate::glas::GRAU), da), true);
        for (i, r) in e.farben.into_iter().enumerate() {
            let (_, _, farbe) = gesicht::BRAUENFARBEN[i];
            let rahmen = if self.maske.brauenfarbe == i { [1.0; 3] } else { rgb(0x4A4A50) };
            draw.fill(r, argb(rahmen, da));
            let innen = [r[0] + 2.0, r[1] + 2.0, r[2] - 4.0, r[3] - 4.0];
            draw.fill(innen, argb(if i == 0 { [0.85; 3] } else { rgb(farbe) }, da));
            if i == 0 {
                draw.fill([innen[0], innen[1], innen[2] / 2.0, innen[3]], argb([0.35; 3], da));
            }
            if drin(r, maus) {
                draw.request_cursor(CursorShape::PointingHand);
                let t = tr(gesicht::BRAUENFARBEN[i].0, gesicht::BRAUENFARBEN[i].1);
                draw.text(t, [r[0], r[1] + 17.0], argb([1.0; 3], da), true);
            }
        }
        let an = |b: bool| if b { tr("an", "on") } else { tr("aus", "off") };
        let texte = [
            format!("{}: {}", tr("Spiegeln", "Mirror"), an(self.spiegeln)),
            format!("{}: {}", tr("Probe", "Test"), an(self.probe)),
            tr("Leeren", "Clear").to_owned(),
            tr("Fertig", "Done").to_owned(),
        ];
        for (r, t) in e.knoepfe.into_iter().zip(texte) {
            fahrt::knopf(draw, r, &t, drin(r, maus), da);
        }
    }
}

fn herz_farbe() -> P3 {
    rgb(0xFF4460)
}

/// Das eine Lager; auch die Eingriffe ins Spiel (`mixins`) greifen darauf zu.
static LAGER: LazyLock<Mutex<Zustand>> = LazyLock::new(|| Mutex::new(Zustand::neu(Instant::now())));
pub fn lager() -> MutexGuard<'static, Zustand> {
    LAGER.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct BetterMenu;

fn spiele(host: &dyn ClientHost, name: &str, laut: f32, hoch: f32, spaeter: u32) {
    let _ = host.play_local_sound(&SoundPlay::ui(name).with_volume(laut).with_pitch(hoch), spaeter);
}

#[mod_api::horizon_mod]
impl Hooks for BetterMenu {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        wahl::melde_an(registrar);
    }
    fn setting_changed(&self, _: &mut dyn ClientHost, _: &mut mod_api::SettingChangedEvent<'_>) {
        wahl::geaendert();
    }

    /// Statt des normalen Hauptmenüs das Lager zeichnen.
    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        let mut z = lager();
        let (maus, jetzt) = (event.screen.mouse, Instant::now());
        if matches!(event.screen.id, "title" | "multiplayer") {
            sprache::frage(host);
        }
        if event.screen.id == "multiplayer" && !wahl::aus() && fahrt::verbunden() {
            // Nach einem Server zeigt das Spiel seine eigene Liste. Die gibt es nur auf Wunsch,
            // sonst geht es zurück in die Eishalle.
            if z.liste > 0 {
                z.liste = 2;
                return Flow::Continue;
            }
            if z.seite != Seite::Himmel {
                z.gehe(Seite::Himmel, jetzt);
            }
            z.umleiten = true;
            z.zeichne_server(&mut *event.draw, [-1.0; 2], jetzt);
            return Flow::Cancel;
        }
        if event.screen.id != "title" || wahl::aus() {
            return Flow::Continue;
        }
        if z.liste == 2 {
            z.liste = 0;
        }
        wahl::miss(maus, jetzt);
        if z.seite == Seite::Himmel {
            z.zeichne_server(&mut *event.draw, maus, jetzt);
            z.zeichne_motd(host, &mut *event.draw, jetzt);
            return Flow::Cancel;
        }
        let text = |i: usize| {
            let (schluessel, ersatz) = TEXTE[i];
            host.text_string(&Text::translate_with_fallback(schluessel, ersatz, Vec::new()))
                .unwrap_or_else(|_| ersatz.to_owned())
        };
        let ton = |n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s);
        z.zeichne(&ton, &text, &|n| host.bake_layer(n), &mut *event.draw, maus, jetzt);
        Flow::Cancel
    }

    /// Ist ein Flug vorbei, das Spiel bitten, die gewählte Seite oder den Server zu öffnen.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        wahl::lies(host);
        cape::melde_club(host.loaded_mod_ids().iter().any(|m| m == "cape_club"));
        let mut z = lager();
        z.takte(Instant::now());
        if let Some((seit, getrennt)) = z.verlaesst {
            let t = seit.elapsed().as_secs_f32();
            if (getrennt && !host.playing()) || t > 8.0 {
                z.verlaesst = None;
            } else if !getrennt && t >= fahrt::VERLASSEN {
                z.verlaesst = Some((seit, true));
                let zurueck = std::mem::take(&mut z.von_aussen);
                drop(z);
                if zurueck {
                    host.set_camera_type(CameraType::FirstPerson);
                }
                if host.disconnect(None).is_err() {
                    lager().verlaesst = None;
                }
                return;
            }
        }
        if z.umleiten {
            match host.request_title(TitleRequest::MainPage) {
                NativeTitleResult::Busy => {}
                _ => z.umleiten = false,
            }
            return;
        }
        if z.seite == Seite::Himmel {
            if !z.angefragt
                && let Some(adresse) = z.abflug()
            {
                match host.request_title(TitleRequest::Connect(adresse)) {
                    NativeTitleResult::Queued => z.angefragt = true,
                    NativeTitleResult::Busy => {}
                    // Darf oder kann die Mod nicht selbst beitreten, hilft die Liste des Spiels.
                    _ => {
                        z.gehe(Seite::Lager, Instant::now());
                        z.liste = 1;
                        let _ = host.request_title(TitleRequest::ServerList);
                    }
                }
            }
            return;
        }
        let Some((knopf, seit)) = z.flug else { return };
        let dauer = if knopf < 2 { FLUG } else { 0.0 };
        if z.angefragt || seit.elapsed().as_secs_f32() < dauer {
            return;
        }
        if knopf == 1 && fahrt::verbunden() {
            z.gehe(Seite::Himmel, Instant::now());
            drop(z);
            // Aufprall und Abklopfen in der Halle, in Ticks ab jetzt.
            for (name, laut, hoch, wann) in [
                ("minecraft:entity.player.big_fall", 0.6, 0.8, 19),
                ("minecraft:block.glass.break", 0.35, 0.7, 19),
                ("minecraft:block.snow.break", 0.9, 0.7, 20),
                ("minecraft:block.snow.step", 0.5, 0.9, 52),
                ("minecraft:item.armor.equip_leather", 0.35, 1.3, 68),
                ("minecraft:block.snow.hit", 0.4, 1.4, 74),
                ("minecraft:block.snow.hit", 0.4, 1.5, 81),
                ("minecraft:block.snow.hit", 0.35, 1.7, 88),
            ] {
                spiele(host, name, laut, hoch, wann);
            }
            return;
        }
        match host.request_title(wunsch(knopf)) {
            NativeTitleResult::Queued => {
                z.angefragt = true;
                z.liste = u8::from(matches!(wunsch(knopf), TitleRequest::ServerList));
            }
            NativeTitleResult::Busy => {}
            _ => z.flug = None,
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id != "title" || wahl::aus() {
            return Flow::Continue;
        }
        if event.button == 0 {
            z.klick_irgendwo(&|n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s), event.screen.mouse, Instant::now());
            if std::mem::take(&mut z.oeffne) {
                drop(z);
                let _ = &host; let _ = KANAL;
            }
        }
        // Die unsichtbaren Knöpfe des normalen Menüs dürfen den Klick nicht bekommen.
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id != "title" || wahl::aus() {
            return Flow::Continue;
        }
        if z.seite == Seite::Gesicht && event.button == 0 {
            z.klick_gesicht(&|n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s), event.screen.mouse, true, Instant::now());
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id != "title" || wahl::aus() {
            return Flow::Continue;
        }
        if z.seite == Seite::Skin && event.scroll[1] != 0.0 {
            z.blaettere_skins(if event.scroll[1] > 0.0 { -1 } else { 1 });
        } else if z.seite == Seite::Cape && event.scroll[1] != 0.0 {
            z.blaettere_capes(if event.scroll[1] > 0.0 { -1 } else { 1 });
        } else if z.seite == Seite::Himmel && z.ziel.is_none() && event.scroll[1] != 0.0 {
            z.blaettere(&|n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s), if event.scroll[1] > 0.0 { -1 } else { 1 });
        }
        Flow::Cancel
    }

    /// Tastatur und Controller: das Markierte wird gedrückt.
    fn screen_action_pre(&self, host: &dyn ClientHost, event: &mut ScreenActionPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id != "title" || wahl::aus() {
            return Flow::Continue;
        }
        let ton = |n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s);
        match event.input.action {
            ScreenAction::Back if z.seite != Seite::Lager => z.zurueck(&ton, Instant::now()),
            ScreenAction::Activate => {
                let Some([x, y, w, h]) = event.input.focused else { return Flow::Continue };
                z.klick_irgendwo(&ton, [x + w / 2.0, y + h / 2.0], Instant::now());
                if std::mem::take(&mut z.oeffne) {
                    drop(z);
                    let _ = &host; let _ = KANAL;
                }
            }
            _ => return Flow::Continue,
        }
        Flow::Cancel
    }

    /// Auf der Skin-Seite tippt man einen Spielernamen.
    fn screen_char_typed_pre(&self, _: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id != "title" || wahl::aus() || z.seite != Seite::Skin {
            return Flow::Continue;
        }
        z.tippe(event.c);
        Flow::Cancel
    }
    /// Eine Skin-Datei, ins Fenster gezogen.
    fn screen_files_dropped(&self, host: &dyn ClientHost, event: &mut ScreenFilesDroppedEvent<'_>) {
        let mut z = lager();
        if event.screen.id == "title" && !wahl::aus() && z.seite == Seite::Cape {
            z.cape_abgelegt(event.paths);
        } else if event.screen.id == "title" && !wahl::aus() && matches!(z.seite, Seite::Lager | Seite::Skin) {
            z.abgelegt(&|n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s), event.paths, Instant::now());
        }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let mut z = lager();
        if event.screen.id == "title" && !wahl::aus() && z.seite == Seite::Skin && !matches!(event.key, "key.keyboard.escape" | "key.keyboard.f8") {
            match event.key {
                "key.keyboard.backspace" => z.radiere(),
                "key.keyboard.enter" | "key.keyboard.keypad.enter" if !event.repeat => z.hole_namen(),
                _ => return Flow::Continue,
            }
            return Flow::Cancel;
        }
        if event.screen.id != "title" || event.repeat {
            return Flow::Continue;
        }
        match event.key {
            "key.keyboard.f8" => {
                wahl::wechsle();
                z.gehe(Seite::Lager, Instant::now());
                Flow::Cancel
            }
            "key.keyboard.escape" if !wahl::aus() && z.seite != Seite::Lager => {
                z.zurueck(&|n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s), Instant::now());
                Flow::Cancel
            }
            taste @ ("key.keyboard.left" | "key.keyboard.right" | "key.keyboard.enter") if !wahl::aus() && z.seite == Seite::Himmel => {
                let ton = |n: &str, l: f32, h: f32, s: u32| spiele(host, n, l, h, s);
                match taste {
                    "key.keyboard.left" => z.blaettere(&ton, -1),
                    "key.keyboard.right" => z.blaettere(&ton, 1),
                    _ => z.springe(&ton, Instant::now()),
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    /// Hinter dem Sturz muss das Spiel nichts weichzeichnen.
    fn menu_background(&self, _: &dyn ClientHost, event: &mut MenuBackgroundEvent<'_>) {
        if lager().reise.is_some_and(|r| r.1.elapsed().as_secs_f32() < 0.5) {
            *event.radius = None;
        }
    }

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        lager().liste = 0;
        if lager().reise.is_some() {
            spiele(host, "minecraft:block.amethyst_block.chime", 0.9, 0.8, 0);
            spiele(host, "minecraft:block.beacon.activate", 0.35, 1.5, 6);
        }
    }

    /// Die Ankunft in der Welt und der Abschied von ihr.
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        let mut z = lager();
        if !host.playing() {
            return;
        }
        z.takte(Instant::now());
        if let Some((seit, _)) = z.verlaesst {
            let t = seit.elapsed().as_secs_f32();
            if !z.von_aussen && t < 0.2 && host.camera_type() == CameraType::FirstPerson {
                z.von_aussen = true;
                host.set_camera_type(CameraType::ThirdPersonBack);
            }
            z.zeichne_abschied(&mut *event.batch, t);
            return;
        }
        let figur_da = host.local_player_arm_skin().is_some_and(|s| !s.0.contains("entity/player"));
        let Some(t) = z.ankunft(Instant::now(), figur_da) else { return };
        if t < fahrt::WECHSEL {
            if !z.von_aussen && t < 0.3 && host.camera_type() == CameraType::FirstPerson {
                z.von_aussen = true;
                host.set_camera_type(CameraType::ThirdPersonBack);
            }
        } else if z.von_aussen {
            z.von_aussen = false;
            host.set_camera_type(CameraType::FirstPerson);
        }
        if !event.gui_hidden {
            z.zeichne_ankunft(&mut *event.batch, t);
        }
    }
    /// Die Figur aus Würfeln, solange sie entsteht oder zerfällt.
    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        if !event.who.local {
            return Flow::Continue;
        }
        let mut z = lager();
        let (t, weg) = match z.szene_in_der_welt() {
            Some(s) => s,
            None => return Flow::Continue,
        };
        if z.von_aussen && z.naehe < 0.75 {
            return Flow::Cancel;
        }
        if !weg && t >= wuerfel::AUFBAU {
            return Flow::Continue;
        }
        drop(z);
        // Der Skin, den das Spiel in dieser Welt zeigt; der im Menü kann ein anderer sein.
        let Some((skin, schmal)) = host.local_player_arm_skin().map(|(s, b)| (s.to_owned(), b)) else { return Flow::Continue };
        let kopf = [
            // Das ist schon die Drehung gegen den Körper, nicht die gegen Süden.
            ((event.player.head_yaw + 180.0).rem_euclid(360.0) - 180.0).to_radians(),
            event.player.pitch.to_radians(),
        ];
        let mut da = true;
        wuerfel::seiten(schmal, t, weg, kopf, &mut |s| {
            // Ein Hauch nach innen, damit kein Nachbarpixel hereinblutet; der Skin zählt hier in 16teln.
            let [u0, v0, u1, v1] = s.skin;
            let (eu, ev) = ((u1 - u0) * 0.01, (v1 - v0) * 0.01);
            let uv = [u0 + eu, v0 + ev, u1 - eu, v1 - ev].map(|v| v / 4.0);
            let [a, b, c, d] = s.ecken;
            da = da && event.draw.quad(&skin, [a, d, c, b], uv, 0xFF_FFFF);
        });
        if da { Flow::Cancel } else { Flow::Continue }
    }
    /// Während der kurzen Szene stören Leben, Hunger und Chat nur.
    fn render_gui_pre(&self, _: &dyn ClientHost, _: &mut RenderGuiPreEvent) -> Flow {
        let mut z = lager();
        if z.von_aussen && z.szene_in_der_welt().is_some() { Flow::Cancel } else { Flow::Continue }
    }
    fn camera_distance(&self, _: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        let mut z = lager();
        if z.von_aussen && z.szene_in_der_welt().is_some() {
            // So steht die Kamera genau im Auge der Figur; `camera_pose` rückt sie dann weg.
            event.distance = 0.0;
        }
    }
    /// Eine ruhige Fahrt um die Figur, nie weiter weg als die normale Ansicht von außen und nie
    /// durch Wände.
    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        let (t, weg) = {
            let mut z = lager();
            match z.szene_in_der_welt() {
                Some(s) if z.von_aussen => s,
                _ => return,
            }
        };
        let (winkel, weit, neigung, innen) = wuerfel::kamera(t, weg);
        let auge = *event.position;
        let ziel = [auge[0], auge[1] - 0.55 * f64::from(1.0 - innen), auge[2]];
        let gier = event.yaw + winkel;
        let nick = neigung + (event.pitch - neigung) * innen;
        let (sg, cg) = f64::from(gier).to_radians().sin_cos();
        let (sn, cn) = f64::from(nick).to_radians().sin_cos();
        let zurueck = [sg * cn, sn, -cg * cn];
        let mut d = 0.0;
        'weg: while d < f64::from(weit) {
            let n = (d + 0.08).min(f64::from(weit));
            let p: [f64; 3] = std::array::from_fn(|i| ziel[i] + zurueck[i] * (n + 0.25));
            let block = p.map(|v| v.floor() as i32);
            for k in host.block_collision(block) {
                let q: [f64; 3] = std::array::from_fn(|i| p[i] - f64::from(block[i]));
                if (0..3).all(|i| q[i] > k[i] - 0.12 && q[i] < k[i + 3] + 0.12) {
                    break 'weg;
                }
            }
            d = n;
        }
        *event.position = std::array::from_fn(|i| ziel[i] + zurueck[i] * d);
        event.yaw = gier;
        event.pitch = nick;
        lager().naehe = d as f32;
    }
    /// Lädt der Server beim Beitreten ein Ressourcenpaket, fällt man einfach weiter.
    fn reload_overlay(&self, _: &dyn ClientHost, _: &mut ReloadOverlayEvent<'_>) -> Flow {
        let z = lager();
        if !wahl::aus() && z.reise.is_some_and(|r| r.1.elapsed().as_secs_f32() < fahrt::LANGE) { Flow::Cancel } else { Flow::Continue }
    }
}

impl Zustand {
    /// Ein Klick auf der offenen Seite.
    pub fn klick_irgendwo(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) {
        glas::geklickt(maus);
        match self.seite {
            Seite::Himmel => {
                if self.klick_server(ton, maus, jetzt) {
                    // Die Liste des Spiels sofort öffnen, ohne Flug.
                    self.flug = Some((LISTE_DIREKT, jetzt));
                    self.angefragt = false;
                }
            }
            Seite::Gesicht => self.klick_gesicht(ton, maus, false, jetzt),
            Seite::Skin => self.klick_skins(ton, maus, jetzt),
            Seite::Cape => self.klick_capes(ton, maus, jetzt),
            Seite::Konto => self.klick_konten(ton, maus, jetzt),
            Seite::Lager if self.flug.is_none() && self.rueck.is_none() => {
                let l = layout(self.groesse[0], self.groesse[1]);
                match l.knoepfe.iter().position(|r| drin(*r, maus)) {
                    Some(i) if self.zeit(jetzt) > KNOEPFE_DA => self.druecke(ton, i, jetzt),
                    _ => self.klick(ton, maus, jetzt),
                }
            }
            Seite::Lager => {}
        }
    }
    fn zurueck(&mut self, ton: Ton<'_>, jetzt: Instant) {
        if self.seite == Seite::Gesicht {
            // Verlassen ohne „Fertig“ verwirft die Änderungen.
            self.maske = skin::maske();
        }
        if self.seite == Seite::Himmel && self.ziel.is_none() {
            self.steige_auf(ton, jetzt);
        } else if self.ziel.is_none() {
            self.gehe(Seite::Lager, jetzt);
        }
    }
}
/// „Knopf“ für die gewöhnliche Serverliste.
const LISTE_DIREKT: usize = 5;
