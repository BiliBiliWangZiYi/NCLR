//! Die Seite, auf der man das Konto wechselt.
use crate::fahrt::{knopf, kurz};
use crate::konto::{self, SPLITSCREEN};
use crate::sprache::t as tr;
use crate::szene::drin;
use crate::{Seite, Ton, Zustand, argb, rgb};
use mod_api::DrawContext;
use std::time::Instant;

struct Platz {
    x: f32,
    breit: f32,
    fertig: [f32; 4],
    laden: [f32; 4],
}
impl Platz {
    fn neu([w, h]: [f32; 2]) -> Self {
        let x = (w * 0.04).floor().max(6.0);
        let breit = (w * 0.46 - x).clamp(204.0, 300.0).floor();
        Self { x, breit, fertig: [x, h - 26.0, breit, 16.0], laden: [x, h - 46.0, breit, 16.0] }
    }
    fn zeile(&self, n: usize) -> [f32; 4] {
        [self.x, 42.0 + n as f32 * 20.0, self.breit, 17.0]
    }
    /// So viele Konten passen untereinander; darunter steht noch der Hinweis.
    fn zeilen(&self) -> usize {
        (((self.laden[1] - 42.0 - 52.0) / 20.0) as usize).max(1)
    }
}

impl Zustand {
    pub fn zeichne_konten(&mut self, draw: &mut dyn DrawContext, maus: [f32; 2], da: f32) {
        let gr @ [_, h] = draw.size();
        let p = Platz::neu(gr);
        let rechts = p.x + p.breit + 10.0;
        crate::glas::seite(draw, rechts, h, da);
        let grau = argb(rgb(crate::glas::GRAU), da);
        draw.text(tr("Account wechseln", "Switch account"), [p.x, 10.0], argb([1.0; 3], da), true);
        let t = kurz(draw, tr("Gilt für Server, nicht im Einzelspieler", "For servers, not for singleplayer"), p.breit);
        draw.text(&t, [p.x, 23.0], grau, true);
        let alle = konto::liste();
        for (n, (name, an)) in alle.iter().take(p.zeilen()).enumerate() {
            let r = p.zeile(n);
            let t = if *an { format!("{name}  ({})", tr("aktiv", "active")) } else { name.clone() };
            knopf(draw, r, &t, *an || drin(r, maus), da);
        }
        let split = konto::an(SPLITSCREEN);
        let hinweis: &[&str] = match (alle.len(), split) {
            (0, _) => tr(&["Du spielst gerade ohne Anmeldung."], &["You are playing without signing in."]),
            (1, false) => tr(
                &["Weitere Accounts kommen vom", "Horizon-Launcher. Melde sie dort an,", "schalte sie hier ein und starte neu."],
                &["More accounts come from the", "Horizon launcher. Sign in there,", "turn them on here and restart."],
            ),
            (1, true) => tr(
                &["Eingeschaltet. Starte Horizon neu;", "dann stehen hier alle Accounts, die", "im Launcher angemeldet sind."],
                &["Turned on. Restart Horizon; then all", "accounts signed in to the launcher", "are listed here."],
            ),
            _ => tr(&["Freunde und Realms bleiben beim", "Account, mit dem du gestartet hast."], &["Friends and Realms stay with the", "account you started with."]),
        };
        for (i, z) in hinweis.iter().enumerate() {
            draw.text(z, [p.x, p.laden[1] - 40.0 + i as f32 * 11.0], grau, true);
        }
        knopf(draw, p.laden, if split { tr("Weitere Accounts: an", "More accounts: on") } else { tr("Weitere Accounts: aus", "More accounts: off") }, drin(p.laden, maus), da);
        knopf(draw, p.fertig, tr("Fertig", "Done"), drin(p.fertig, maus), da);
    }

    pub fn klick_konten(&mut self, ton: Ton<'_>, maus: [f32; 2], jetzt: Instant) {
        let p = Platz::neu(self.groesse);
        if let Some(n) = (0..konto::liste().len().min(p.zeilen())).find(|n| drin(p.zeile(*n), maus)) {
            konto::waehle(n);
            ton("minecraft:item.armor.equip_leather", 0.7, 1.0, 0);
            return;
        }
        if drin(p.laden, maus) {
            konto::schalte(SPLITSCREEN);
        } else if drin(p.fertig, maus) {
            self.gehe(Seite::Lager, jetzt);
        } else {
            return;
        }
        ton("minecraft:ui.button.click", 0.25, 1.0, 0);
    }
}
