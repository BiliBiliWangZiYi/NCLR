//! Die Seite, auf der man den Skin wechselt: links die Auswahl, rechts trägt ihn die Figur gleich.
use crate::compat::*;
use crate::fahrt::{knopf, kurz, mittig};
use crate::skin::{self, Haut};
use crate::sprache::t as tr;
use crate::szene::drin;
use crate::{Ton, Zustand, argb, rgb};
use mod_api::{CursorShape, DrawContext};
use std::path::PathBuf;
use std::time::Instant;

/// Größe einer Kachel samt Abstand.
const KACHEL: [f32; 2] = [50.0, 50.0];

#[derive(Default)]
pub struct SkinSeite {
    name: String,
    /// Erste gezeigte Reihe.
    reihe: usize,
    /// Welcher Knopf auf den zweiten Klick wartet, und seit wann.
    sicher: Option<(usize, Instant)>,
}

/// Wo auf der Seite was liegt.
struct Platz {
    x: f32,
    breit: f32,
    feld: [f32; 4],
    holen: [f32; 4],
    datei: [f32; 4],
    gitter: [f32; 4],
    spalten: usize,
    reihen: usize,
    /// Arme, Löschen, für das Konto übernehmen, Fertig.
    knoepfe: [[f32; 4]; 4],
}
impl Platz {
    fn neu([w, h]: [f32; 2]) -> Self {
        let x = (w * 0.04).floor().max(6.0);
        let breit = (w * 0.52 - x).clamp(210.0, 360.0).floor();
        let gitter = [x, 60.0, breit, (h - 60.0 - 66.0).max(KACHEL[1])];
        let halb = ((breit - 4.0) / 2.0).floor();
        let (o, u) = (h - 46.0, h - 26.0);
        Self {
            x,
            breit,
            feld: [x, 38.0, breit - 98.0, 16.0],
            holen: [x + breit - 94.0, 38.0, 42.0, 16.0],
            datei: [x + breit - 48.0, 38.0, 48.0, 16.0],
            gitter,
            spalten: ((breit / KACHEL[0]) as usize).max(1),
            reihen: ((gitter[3] / KACHEL[1]) as usize).max(1),
            knoepfe: [[x, o, halb, 16.0], [x + halb + 4.0, o, halb, 16.0], [x, u, halb, 16.0], [x + halb + 4.0, u, halb, 16.0]],
        }
    }
    fn kachel(&self, n: usize, reihe: usize) -> Option<[f32; 4]> {
        let zeile = (n / self.spalten).checked_sub(reihe).filter(|z| *z < self.reihen)?;
        let [x, y, ..] = self.gitter;
        Some([x + (n % self.spalten) as f32 * KACHEL[0], y + zeile as f32 * KACHEL[1], KACHEL[0] - 4.0, KACHEL[1] - 4.0])
    }
}

/// Der Kopf von vorne, Pixel für Pixel; so braucht er keinen Platz im Atlas des Spiels.
pub fn kopf(draw: &mut dyn DrawContext, h: &Haut, [x, y]: [f32; 2], g: f32, da: f32) {
    for spalte in [8, 40] {
        for r in 0..8 {
            for c in 0..8 {
                if let Some(f) = h.farbe(spalte + c, 8 + r) {
                    draw.fill([x + c as f32 * g, y + r as f32 * g, g, g], argb(rgb(f & 0xFF_FFFF), da));
                }
            }
        }
    }
}

impl Zustand {
    pub fn zeichne_skins(&mut self, draw: &mut dyn DrawContext, maus: [f32; 2], da: f32) {
        let gr @ [_, h] = draw.size();
        let p = Platz::neu(gr);
        let rechts = p.x + p.breit + 10.0;
        crate::glas::seite(draw, rechts, h, da);
        crate::capeseite::zeichne_reiter(draw, gr, 0, maus, da);
        let grau = argb(rgb(crate::glas::GRAU), da);
        let hinweis = kurz(draw, tr("Name tippen, Datei wählen oder PNG reinziehen", "Type a name, pick a file or drop a PNG"), p.breit);
        draw.text(&hinweis, [p.x, 25.0], grau, true);

        let [fx, fy, ..] = p.feld;
        crate::glas::rund(draw, p.feld, 3.0, argb([1.0; 3], 0.10 * da));
        let blinkt = if self.takt.elapsed().as_millis() / 500 % 2 == 0 { "_" } else { "" };
        if self.skinseite.name.is_empty() {
            draw.text(tr("Spielername", "Player name"), [fx + 5.0, fy + 4.0], argb(rgb(0x8A8A90), da), false);
        } else {
            draw.text(&format!("{}{blinkt}", self.skinseite.name), [fx + 5.0, fy + 4.0], argb([1.0; 3], da), true);
        }
        knopf(draw, p.holen, tr("Holen", "Get"), drin(p.holen, maus), da);
        knopf(draw, p.datei, tr("Datei", "File"), drin(p.datei, maus), da);

        // Erst das eigene Konto, dann der Ordner.
        let (alle, wahl, konto, meldung) = skin::mit(|s| {
            let mut alle = vec![("Account".to_owned(), s.konto.clone(), s.wahl.is_none())];
            alle.extend(s.liste.iter().map(|e| (e.datei[..e.datei.len() - 4].to_owned(), Some(e.haut.clone()), s.wahl.as_ref() == Some(&e.datei))));
            (alle, s.aktuell().filter(|_| s.wahl.is_some()).cloned(), s.konto_name.is_some(), s.meldung.clone())
        });
        let zeilen = alle.len().div_ceil(p.spalten);
        self.skinseite.reihe = self.skinseite.reihe.min(zeilen.saturating_sub(p.reihen));
        for (n, (name, haut, an)) in alle.iter().enumerate() {
            let Some(r @ [x, y, b, _]) = p.kachel(n, self.skinseite.reihe) else { continue };
            let hell = drin(r, maus);
            crate::glas::kachel(draw, r, *an, hell, da);
            let (kx, ky) = (x + (b - 24.0) / 2.0, y + 5.0);
            match haut {
                Some(haut) => kopf(draw, haut, [kx, ky], 3.0, da),
                None => mittig(draw, "?", x + b / 2.0, y + 13.0, grau),
            }
            let name = kurz(draw, name, b - 4.0);
            mittig(draw, &name, x + b / 2.0, y + 34.0, argb([1.0; 3], da));
            if da > 0.5 {
                draw.focus_target(r, ());
            }
            if hell {
                draw.request_cursor(CursorShape::PointingHand);
            }
        }
        if zeilen > p.reihen {
            let [x, y, b, _] = p.gitter;
            let hoch = p.reihen as f32 * KACHEL[1] - 4.0;
            let teil = hoch / zeilen as f32;
            draw.fill([x + b + 4.0, y, 2.0, hoch], argb([1.0; 3], 0.15 * da));
            draw.fill([x + b + 4.0, y + teil * self.skinseite.reihe as f32, 2.0, teil * p.reihen as f32], argb([1.0; 3], da));
        }

        if let Some((text, gut, _)) = meldung.filter(|m| m.2.elapsed().as_secs() < 9) {
            let text = kurz(draw, &text, p.breit);
            draw.text(&text, [p.x, h - 59.0], argb(rgb(if gut { 0x9BE8A8 } else { 0xFF9A8A }), da), true);
        }
        let fragt = |n: usize| self.skinseite.sicher.is_some_and(|s| s.0 == n && s.1.elapsed().as_secs() < 5);
        let schmal = wahl.as_ref().is_some_and(|w| w.schmal);
        let texte = [
            if schmal { tr("Arme: schmal", "Arms: slim") } else { tr("Arme: breit", "Arms: wide") },
            if fragt(1) { tr("Wirklich löschen?", "Really delete?") } else { tr("Löschen", "Delete") },
            if fragt(2) { tr("Wirklich ändern?", "Really change it?") } else { tr("Ins Konto laden", "Set on account") },
            tr("Fertig", "Done"),
        ];
        for (n, (r, t)) in p.knoepfe.into_iter().zip(texte).enumerate() {
            // Was gerade nicht geht, ist blass.
            let geht = n == 3 || wahl.is_some() && (n != 2 || konto);
            let t = kurz(draw, t, r[2] - 6.0);
            if geht {
                knopf(draw, r, &t, drin(r, maus), da);
            } else {
                crate::glas::matt(draw, r, &t, da);
            }
        }
    }

    pub fn klick_skins(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) {
        let p = Platz::neu(self.groesse);
        if drin(crate::capeseite::reiter(self.groesse)[1], maus) {
            ton("minecraft:ui.button.click", 0.25, 1.0, 0);
            self.gehe(crate::Seite::Cape, jetzt);
            return;
        }
        let sicher = self.skinseite.sicher.take().filter(|s| s.1.elapsed().as_secs() < 5).map(|s| s.0);
        let zahl = skin::mit(|s| s.liste.len()) + 1;
        if let Some(n) = (0..zahl).find(|n| p.kachel(*n, self.skinseite.reihe).is_some_and(|r| drin(r, maus))) {
            skin::mit(|s| {
                let datei = n.checked_sub(1).and_then(|n| s.liste.get(n)).map(|e| e.datei.clone());
                s.waehle(datei);
                if n == 0 {
                    s.frage_konto();
                }
            });
            ton("minecraft:item.armor.equip_leather", 0.7, 1.1, 0);
            return;
        }
        if drin(p.holen, maus) {
            self.hole_namen();
        } else if drin(p.datei, maus) {
            skin::mit(skin::Skins::suche_datei);
        } else if let Some(n) = p.knoepfe.iter().position(|r| drin(*r, maus)) {
            let gewaehlt = skin::mit(|s| s.wahl.is_some());
            match n {
                3 => self.gehe(crate::Seite::Lager, jetzt),
                _ if !gewaehlt => return,
                0 => skin::mit(skin::Skins::arme_wechseln),
                1 if sicher == Some(1) => skin::mit(skin::Skins::loesche),
                2 if sicher == Some(2) => skin::mit(skin::Skins::uebernimm),
                2 if skin::mit(|s| s.konto_name.is_none()) => return,
                // Beides lässt sich nicht mit einem Klick zurücknehmen, also lieber zweimal fragen.
                n => self.skinseite.sicher = Some((n, Instant::now())),
            }
        } else {
            return;
        }
        ton("minecraft:ui.button.click", 0.25, 1.0, 0);
    }

    pub fn tippe(&mut self, c: char) {
        // Mehr als das kommt in keinem Spielernamen vor.
        if (c.is_ascii_alphanumeric() || c == '_') && self.skinseite.name.len() < 16 {
            self.skinseite.name.push(c);
        }
    }
    pub fn radiere(&mut self) {
        self.skinseite.name.pop();
    }
    pub fn hole_namen(&mut self) {
        let name = std::mem::take(&mut self.skinseite.name);
        skin::mit(|s| s.hole(&name));
    }
    pub fn blaettere_skins(&mut self, um: i32) {
        self.skinseite.reihe = self.skinseite.reihe.saturating_add_signed(um as isize);
    }
    /// Dateien, die jemand ins Fenster gezogen hat.
    pub fn abgelegt(&mut self, ton: Ton<'_>, pfade: &[PathBuf], jetzt: Instant) {
        let png = |p: &&PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        for p in pfade.iter().filter(png).take(20) {
            skin::mit(|s| s.nimm_datei(p));
        }
        if pfade.iter().any(|p| png(&p)) {
            ton("minecraft:item.armor.equip_leather", 0.8, 1.0, 0);
        }
        if self.seite != crate::Seite::Skin && pfade.iter().any(|p| png(&p)) {
            self.gehe(crate::Seite::Skin, jetzt);
        }
    }
}
