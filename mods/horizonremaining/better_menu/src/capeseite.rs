//! Der Reiter „Cape“ neben dem Skin: links die Auswahl, rechts dreht die Figur den Rücken her.
use crate::compat::*;
use crate::cape::klub::{self, Wunsch};
use crate::cape::male::{Weise, umhang};
use crate::fahrt::{knopf, kurz, mittig};
use crate::sprache::t as tr;
use crate::szene::drin;
use crate::{Seite, Ton, Zustand, argb, rgb};
use mod_api::{CursorShape, DrawContext};
use std::path::PathBuf;
use std::time::Instant;

const KACHEL: [f32; 2] = [50.0, 66.0];

#[derive(Default)]
pub struct CapeSeite {
    /// Welcher Knopf auf den zweiten Klick wartet, und seit wann.
    sicher: Option<(usize, Instant)>,
    reihe: usize,
}
struct Platz {
    x: f32,
    breit: f32,
    /// Bild aussuchen, anzeigen, für alle anziehen, für alle ausziehen, Fertig.
    knoepfe: [[f32; 4]; 5],
    gitter: [f32; 4],
    spalten: usize,
    reihen: usize,
}
impl Platz {
    fn neu([w, h]: [f32; 2]) -> Self {
        let x = (w * 0.04).floor().max(6.0);
        let breit = (w * 0.52 - x).clamp(210.0, 360.0).floor();
        let halb = ((breit - 4.0) / 2.0).floor();
        let gitter = [x, 92.0, breit, (h - 92.0 - 46.0).max(KACHEL[1])];
        Self {
            x,
            breit,
            knoepfe: [
                [x, 38.0, halb, 16.0],
                [x + halb + 4.0, 38.0, halb, 16.0],
                [x, 58.0, halb, 16.0],
                [x + halb + 4.0, 58.0, halb, 16.0],
                [x, h - 26.0, breit, 16.0],
            ],
            gitter,
            spalten: ((breit / KACHEL[0]) as usize).max(1),
            reihen: ((gitter[3] / KACHEL[1]) as usize).max(1),
        }
    }
    fn kachel(&self, n: usize) -> [f32; 4] {
        let [x, y, ..] = self.gitter;
        [x + (n % self.spalten) as f32 * KACHEL[0], y + (n / self.spalten) as f32 * KACHEL[1], KACHEL[0] - 4.0, KACHEL[1] - 4.0]
    }
    fn je_blatt(&self) -> usize {
        self.spalten * self.reihen
    }
}

/// „Skin“ und „Cape“ oben auf beiden Seiten.
pub fn reiter([w, _]: [f32; 2]) -> [[f32; 4]; 2] {
    let x = (w * 0.04).floor().max(6.0);
    [[x, 5.0, 46.0, 15.0], [x + 50.0, 5.0, 46.0, 15.0]]
}
pub fn zeichne_reiter(draw: &mut dyn DrawContext, gr: [f32; 2], an: usize, maus: [f32; 2], da: f32) {
    for (n, (r, t)) in reiter(gr).into_iter().zip(["Skin", "Cape"]).enumerate() {
        let hell = drin(r, maus);
        crate::glas::knopf(draw, r, t, n == an || hell, da);
    }
}

impl Zustand {
    fn blatt_capes(&self, p: &Platz, k: &klub::Klub) -> Vec<klub::Gesehen> {
        k.getroffen().into_iter().skip(self.capeseite.reihe * p.spalten).take(p.je_blatt()).cloned().collect()
    }
    /// Welche Bilder die offene Seite braucht, für den Eingriff ins Spiel.
    pub fn capes_noetig(&self) -> Vec<(String, Wunsch)> {
        if self.seite != Seite::Cape {
            return Vec::new();
        }
        let k = klub::klub();
        self.blatt_capes(&Platz::neu(self.groesse), &k).into_iter().map(|g| (g.cape.id, Wunsch::Klein)).collect()
    }

    pub fn zeichne_capes(&mut self, draw: &mut dyn DrawContext, maus: [f32; 2], da: f32) {
        let gr @ [_, h] = draw.size();
        let p = Platz::neu(gr);
        let rechts = p.x + p.breit + 10.0;
        crate::glas::seite(draw, rechts, h, da);
        zeichne_reiter(draw, gr, 1, maus, da);
        let grau = argb(rgb(crate::glas::GRAU), da);
        let mut k = klub::klub();
        k.bereite_vor();
        let hinweis = kurz(draw, tr("PNG, JPG oder GIF, geht auch per Reinziehen", "PNG, JPG or GIF; you can also drop it here"), p.breit);
        draw.text(&hinweis, [p.x, 25.0], grau, true);

        let fragt = |n: usize| self.capeseite.sicher.is_some_and(|s| s.0 == n && s.1.elapsed().as_secs() < 5);
        let (cape, konto) = (k.eigener.is_some(), k.konto.is_some());
        let sicher = tr("Sicher? Nochmal", "Sure? Again");
        let texte = [
            (tr("Bild aussuchen", "Choose a picture"), !k.arbeitet),
            (if k.an { tr("Bei mir: an", "On me: on") } else { tr("Bei mir: aus", "On me: off") }, cape),
            (if fragt(2) { sicher } else { tr("Für alle anziehen", "Wear for everyone") }, cape && konto && !k.arbeitet),
            (if fragt(3) { sicher } else { tr("Für alle ausziehen", "Off for everyone") }, konto && !k.arbeitet),
            (tr("Fertig", "Done"), true),
        ];
        for (r, (t, geht)) in p.knoepfe.into_iter().zip(texte) {
            let t = kurz(draw, t, r[2] - 6.0);
            if geht {
                knopf(draw, r, &t, drin(r, maus), da);
            } else {
                crate::glas::matt(draw, r, &t, da);
            }
        }

        let zahl = k.zahl_getroffen();
        self.capeseite.reihe = self.capeseite.reihe.min(zahl.div_ceil(p.spalten).saturating_sub(p.reihen));
        let zeile = if zahl == 0 {
            tr("Capes von anderen, die du triffst, landen hier.", "Capes of others you meet gather here.")
        } else {
            tr("Von anderen, zum Selbstanziehen", "From others, to wear yourself")
        };
        let zeile = kurz(draw, zeile, p.breit);
        draw.text(&zeile, [p.x, 80.0], grau, true);
        for (n, g) in self.blatt_capes(&p, &k).iter().enumerate() {
            let r @ [x, y, b, hoch] = p.kachel(n);
            let hell = drin(r, maus);
            crate::glas::kachel(draw, r, false, hell, da);
            if da > 0.95 {
                umhang(draw, &g.cape.id, Weise::von(&g.cape, Weise::Klein), [x + (b - 28.0) / 2.0, y + 4.0], 44.8, 0.0);
            }
            let name = kurz(draw, if g.von.is_empty() { "?" } else { &g.von }, b - 4.0);
            mittig(draw, &name, x + b / 2.0, y + hoch - 10.0, argb([1.0; 3], da));
            if da > 0.5 {
                draw.focus_target(r, ());
            }
            if hell {
                draw.request_cursor(CursorShape::PointingHand);
            }
        }
        let meldung = if k.arbeitet {
            Some((tr("Moment ...", "One moment ...").to_owned(), 0xAEBED6))
        } else {
            k.meldung.as_ref().filter(|m| m.2.elapsed().as_secs() < 9).map(|(t, schlecht, _)| (t.clone(), if *schlecht { 0xFF9A8A } else { 0x9BE8A8 }))
        };
        if let Some((t, farbe)) = meldung {
            let t = kurz(draw, &t, p.breit);
            draw.text(&t, [p.x, h - 39.0], argb(rgb(farbe), da), true);
        }
    }

    pub fn klick_capes(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) {
        let p = Platz::neu(self.groesse);
        let sicher = self.capeseite.sicher.take().filter(|s| s.1.elapsed().as_secs() < 5).map(|s| s.0);
        let mut k = klub::klub();
        if drin(reiter(self.groesse)[0], maus) {
            drop(k);
            self.gehe(Seite::Skin, jetzt);
        } else if let Some(n) = p.knoepfe.iter().position(|r| drin(*r, maus)) {
            let (cape, konto) = (k.eigener.is_some(), k.konto.is_some() && !k.arbeitet);
            match n {
                0 => k.frage_datei(),
                1 if cape => {
                    k.an = !k.an;
                    k.merke();
                }
                2 if cape && konto && sicher == Some(2) => k.in_den_skin(true),
                3 if konto && sicher == Some(3) => k.in_den_skin(false),
                2 | 3 if konto && (cape || n == 3) => self.capeseite.sicher = Some((n, Instant::now())),
                4 => {
                    drop(k);
                    self.gehe(Seite::Lager, jetzt);
                }
                _ => return,
            }
        } else {
            let hier = self.blatt_capes(&p, &k);
            let Some(g) = hier.iter().enumerate().find(|(n, _)| drin(p.kachel(*n), maus)).map(|g| g.1) else { return };
            k.nimm(&g.cape.id);
            drop(k);
            ton("minecraft:item.armor.equip_leather", 0.7, 1.1, 0);
            return;
        }
        ton("minecraft:ui.button.click", 0.25, 1.0, 0);
    }
    pub fn blaettere_capes(&mut self, um: i32) {
        self.capeseite.reihe = self.capeseite.reihe.saturating_add_signed(um as isize);
    }
    /// Ein Bild, auf die offene Cape-Seite gezogen.
    pub fn cape_abgelegt(&mut self, pfade: &[PathBuf]) {
        if let Some(p) = pfade.first() {
            klub::klub().nimm_datei(p.clone());
        }
    }
}
