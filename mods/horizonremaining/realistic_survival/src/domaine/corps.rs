//! Température corporelle, acclimatation et mouillure (§5 et §6.2).

use super::reglages::Reglages;
use super::vetements::{self, Equipement, isolation_utile};

/// L'état du corps, du plus froid au plus chaud (§5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EtatCorps {
    MortFroid,
    HypothermieSevere,
    Hypothermie,
    Frissons,
    Normal,
    Chaud,
    Hyperthermie,
    CoupDeChaleur,
    MortChaud,
}

impl EtatCorps {
    pub fn nom(self) -> &'static str {
        match self {
            EtatCorps::MortFroid => "mort de froid",
            EtatCorps::HypothermieSevere => "hypothermie sévère",
            EtatCorps::Hypothermie => "hypothermie",
            EtatCorps::Frissons => "frissons",
            EtatCorps::Normal => "normal",
            EtatCorps::Chaud => "chaud",
            EtatCorps::Hyperthermie => "hyperthermie",
            EtatCorps::CoupDeChaleur => "coup de chaleur",
            EtatCorps::MortChaud => "mort de chaud",
        }
    }
}

/// Seuil des frissons quand les graisses manquent (§10).
pub const FRISSONS_GRAISSES_BASSES: f32 = 36.8;
/// Frissons et hypothermie : la nutrition baisse 30 % plus vite (on brûle des réserves).
pub const FAIM_AU_FROID: f32 = 1.3;

/// Seuil effectif des frissons : celui des réglages, avancé quand les graisses manquent.
pub fn seuil_frissons(r: &Reglages, graisses_basses: bool) -> f32 {
    if graisses_basses {
        r.seuil_frissons.max(FRISSONS_GRAISSES_BASSES)
    } else {
        r.seuil_frissons
    }
}

/// Classe une température corporelle. `graisses_basses` avance les frissons à 36,8 °C (§10).
pub fn etat(t: f32, r: &Reglages, graisses_basses: bool) -> EtatCorps {
    // Un NaN ferait échouer chaque comparaison et tomberait dans l'état le plus grave.
    if !t.is_finite() {
        return EtatCorps::Normal;
    }
    let frissons = seuil_frissons(r, graisses_basses);
    if t < r.seuil_mort_froid {
        EtatCorps::MortFroid
    } else if t < r.seuil_hypothermie_severe {
        EtatCorps::HypothermieSevere
    } else if t < r.seuil_hypothermie {
        EtatCorps::Hypothermie
    } else if t < frissons {
        EtatCorps::Frissons
    } else if t <= r.seuil_chaud {
        EtatCorps::Normal
    } else if t <= r.seuil_hyperthermie {
        EtatCorps::Chaud
    } else if t <= r.seuil_coup_de_chaleur {
        EtatCorps::Hyperthermie
    } else if t <= r.seuil_mort_chaud {
        EtatCorps::CoupDeChaleur
    } else {
        EtatCorps::MortChaud
    }
}

/// Zone de confort ressentie, décalée par l'acclimatation.
pub fn confort(acclimatation: f32, r: &Reglages) -> (f32, f32) {
    let d = acclimatation.clamp(-1.0, 1.0) * r.acclimatation_max;
    (r.confort_bas + d, r.confort_haut + d)
}

/// Activité du joueur pendant la seconde écoulée.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Activite {
    pub sprint: bool,
    pub minage: bool,
}

/// Zone de confort décalée par les vêtements (O6 de la revue d'Antigravity, 13/12/2026) : chaque
/// point d'isolation utile la descend de 2,5 °C, chaque point de ventilation la monte de 1,5 °C.
/// Le métal compte en négatif sans plafond : quatre pièces de fer pèsent plus qu'une. Une tenue de
/// fourrure sèche rend l'hiver vivable ; trempée, elle perd l'essentiel de son effet.
pub fn confort_habille(acclimatation: f32, equipement: &Equipement, mouillure: f32, r: &Reglages) -> (f32, f32) {
    let (bas, haut) = confort(acclimatation, r);
    let iso = isolation_utile(equipement, mouillure);
    let vent = equipement.ventilation;
    let iso = if iso.is_finite() { iso } else { 0.0 };
    let vent = if vent.is_finite() { vent } else { 0.0 };
    // Le haut de la zone ne passe jamais sous le bas.
    let bas = bas - iso * DECALAGE_ISOLATION;
    let haut = (haut + vent * DECALAGE_VENTILATION).max(bas + 1.0);
    (bas, haut)
}

/// °C de confort gagnés vers le froid par point d'isolation utile.
pub const DECALAGE_ISOLATION: f32 = 2.5;
/// °C de confort gagnés vers le chaud par point de ventilation.
pub const DECALAGE_VENTILATION: f32 = 1.5;

/// Température vers laquelle le corps tend, la zone de confort étant celle du joueur habillé.
pub fn cible(t_res: f32, acclimatation: f32, activite: Activite, equipement: &Equipement, mouillure: f32, r: &Reglages) -> f32 {
    let (bas, haut) = confort_habille(acclimatation, equipement, mouillure, r);
    let mut c = 37.0 - (bas - t_res).max(0.0) * 0.12 + (t_res - haut).max(0.0) * 0.10;
    if activite.sprint {
        c += 0.6;
    }
    if activite.minage {
        c += 0.3;
    }
    c
}

/// Avance la température du corps de `dt` secondes.
///
/// `homeostasie` : le joueur n'a ni soif ni faim ; entre `seuil_frissons` et `seuil_chaud`
/// (36,5 et 37,5 °C par défaut), le corps revient de lui-même vers 37 °C quand la cible est dans
/// cette plage.
pub fn pas(
    t: f32,
    cible: f32,
    equipement: &Equipement,
    mouillure: f32,
    dt: f32,
    homeostasie: bool,
    r: &Reglages,
) -> f32 {
    let isolation = if cible < t {
        isolation_utile(equipement, mouillure)
    } else {
        equipement.ventilation
    };
    let k = r.k_base / (1.0 + isolation.max(-0.5));
    let mut nouveau = t + (cible - t) * (1.0 - (-k * dt).exp());
    let normal = r.seuil_frissons..=r.seuil_chaud;
    if homeostasie && normal.contains(&nouveau) && normal.contains(&cible) {
        nouveau += (37.0 - nouveau) * (1.0 - (-2.0 * r.k_base * dt).exp());
    }
    nouveau
}

/// Fait glisser l'acclimatation : une heure de jeu hors du confort la pousse au bout, une heure
/// dans le confort la ramène à 0.
pub fn acclimater(acclimatation: f32, t_res: f32, dt: f32, r: &Reglages) -> f32 {
    let (bas, haut) = (r.confort_bas, r.confort_haut);
    let vitesse = dt / 3600.0;
    let a = acclimatation;
    let vers = if t_res < bas {
        -1.0
    } else if t_res > haut {
        1.0
    } else {
        0.0
    };
    let ecart = vers - a;
    (a + ecart.signum() * vitesse.min(ecart.abs())).clamp(-1.0, 1.0)
}

/// Ce qui mouille ou sèche le joueur pendant la seconde écoulée.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sechage {
    pub pluie_a_decouvert: bool,
    pub nage: bool,
    pub pres_du_feu: bool,
    pub au_soleil: bool,
    pub t_amb: f32,
    pub humidite: f32,
    /// Vent ressenti en km/h : il sèche (§11.4).
    pub vent_kmh: f32,
}

/// Nouvelle mouillure (0 à 1) après `dt` secondes. `impermeable` : part du corps couverte d'enduit
/// (0 à 1, `vetements::Equipement::impermeable`) ; couvert en entier, on se mouille trois fois moins
/// sous la pluie (§6.1), et chaque pièce enduite en donne le quart (lot A2). L'enduit n'arrête pas
/// l'eau où l'on nage (arbitrage B3).
pub fn mouillure(m: f32, s: &Sechage, impermeable: f32, dt: f32) -> f32 {
    let part = if impermeable.is_finite() { impermeable.clamp(0.0, 1.0) } else { 0.0 };
    let protection = 1.0 - part * (1.0 - vetements::PROTECTION_ENDUIT);
    let mut gain = 0.0;
    if s.nage {
        gain += 0.20;
    }
    // 40 s de pluie pour être trempé : traverser une cour ne suffit plus (O8 c).
    if s.pluie_a_decouvert {
        gain += 0.025 * protection;
    }
    let mut sechage = 0.01;
    if s.pres_du_feu {
        sechage += 0.04;
    }
    if s.au_soleil {
        sechage += 0.02;
    }
    // Le vent sèche : +1 %/s à 25 km/h, +2 %/s au plus.
    if s.vent_kmh.is_finite() && s.vent_kmh > 0.0 {
        sechage += (s.vent_kmh / 2500.0).min(0.02);
    }
    if s.t_amb > 25.0 && s.humidite < 0.5 {
        sechage += 0.01;
    }
    if !s.au_soleil && s.humidite > 0.8 {
        sechage *= 0.5;
    }
    if gain > 0.0 {
        sechage = 0.0;
    }
    (m + (gain - sechage) * dt).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r() -> Reglages {
        Reglages::default()
    }

    #[test]
    fn les_seuils_du_tableau() {
        let r = r();
        assert_eq!(etat(27.0, &r, false), EtatCorps::MortFroid);
        assert_eq!(etat(30.0, &r, false), EtatCorps::HypothermieSevere);
        assert_eq!(etat(34.0, &r, false), EtatCorps::Hypothermie);
        assert_eq!(etat(36.0, &r, false), EtatCorps::Frissons);
        assert_eq!(etat(37.0, &r, false), EtatCorps::Normal);
        assert_eq!(etat(36.7, &r, true), EtatCorps::Frissons);
        assert_eq!(etat(37.8, &r, false), EtatCorps::Chaud);
        assert_eq!(etat(39.0, &r, false), EtatCorps::Hyperthermie);
        assert_eq!(etat(40.0, &r, false), EtatCorps::CoupDeChaleur);
        assert_eq!(etat(42.0, &r, false), EtatCorps::MortChaud);
    }

    #[test]
    fn la_zone_tempere_ne_change_rien() {
        assert_eq!(cible(20.0, 0.0, Activite::default(), &Equipement::default(), 0.0, &r()), 37.0);
    }

    /// Scénario de qualité de l'architecture : nu, sec, -11 °C ressentis, 37 °C → sous 35 °C
    /// en 3 à 6 minutes de jeu.
    #[test]
    fn un_joueur_nu_dans_le_froid_refroidit_en_quelques_minutes() {
        let r = r();
        let c = cible(-11.0, 0.0, Activite::default(), &Equipement::default(), 0.0, &r);
        let mut t = 37.0;
        let mut secondes = 0;
        while t >= 35.0 && secondes < 3600 {
            t = pas(t, c, &Equipement::default(), 0.0, 1.0, true, &r);
            secondes += 1;
        }
        assert!((180..=360).contains(&secondes), "{secondes} s");
    }

    #[test]
    fn les_vetements_chauds_ralentissent_la_perte() {
        let r = r();
        let manteau = Equipement {
            isolation: 4.0,
            ..Default::default()
        };
        let nu = pas(37.0, 30.0, &Equipement::default(), 0.0, 60.0, false, &r);
        let habille = pas(37.0, 30.0, &manteau, 0.0, 60.0, false, &r);
        assert!(habille > nu);
    }

    #[test]
    fn l_acclimatation_met_une_heure() {
        let r = r();
        let mut a = 0.0;
        for _ in 0..1800 {
            a = acclimater(a, -5.0, 1.0, &r);
        }
        assert!((a + 0.5).abs() < 1e-3);
        for _ in 0..3600 {
            a = acclimater(a, -5.0, 1.0, &r);
        }
        assert_eq!(a, -1.0);
        assert_eq!(confort(a, &r), (11.0, 22.0));
    }

    #[test]
    fn la_pluie_mouille_et_le_feu_seche() {
        let pluie = Sechage {
            pluie_a_decouvert: true,
            ..Default::default()
        };
        assert!((mouillure(0.0, &pluie, 0.0, 20.0) - 0.5).abs() < 1e-4);
        assert!((mouillure(0.0, &pluie, 1.0, 20.0) - 0.5 / 3.0).abs() < 1e-4);
        // Une pièce enduite sur quatre : un quart de la protection.
        let quart = 0.5 * (1.0 - 0.25 * 2.0 / 3.0);
        assert!((mouillure(0.0, &pluie, 0.25, 20.0) - quart).abs() < 1e-4);
        // Une valeur hors bornes ou non finie ne protège pas plus qu'un corps entier.
        assert!((mouillure(0.0, &pluie, 9.0, 20.0) - 0.5 / 3.0).abs() < 1e-4);
        assert!((mouillure(0.0, &pluie, f32::NAN, 20.0) - 0.5).abs() < 1e-4);
        let feu = Sechage {
            pres_du_feu: true,
            t_amb: 15.0,
            humidite: 0.4,
            ..Default::default()
        };
        assert!((mouillure(0.5, &feu, 0.0, 10.0) - 0.0).abs() < 1e-4);
    }

    #[test]
    fn l_enduit_n_arrete_pas_l_eau_ou_l_on_nage() {
        let nage = Sechage { nage: true, ..Default::default() };
        assert_eq!(mouillure(0.0, &nage, 1.0, 2.0), mouillure(0.0, &nage, 0.0, 2.0));
        assert!((mouillure(0.0, &nage, 1.0, 2.0) - 0.4).abs() < 1e-4);
    }

    /// L'ensemble le plus isolant (fourrure doublée de fourrure et enduite, jambières de cuir
    /// doublées) : le corps doit encore bouger de façon sensible (arbitrage B1).
    #[test]
    fn le_corps_bouge_encore_sous_l_ensemble_le_plus_isolant() {
        use super::super::vetements::{Couture, Doublure, bilan, piece_cousue};
        let r = r();
        let tout = Couture { doublure: Some(Doublure::Fourrure), enduit: true };
        let pieces: Vec<_> = ["realistic_survival:fur_hat", "realistic_survival:fur_coat", "minecraft:leather_leggings", "realistic_survival:fur_boots"]
            .iter()
            .map(|id| piece_cousue(id, tout).unwrap())
            .collect();
        let e = bilan(&pieces, -40.0);
        assert_eq!(e.isolation, 8.0 + 6.0 + 3.0 + 6.0);
        let repos = Activite::default();
        // Sec à -40 °C, il tient : le corps ne refroidit pas.
        let sec = cible(-40.0, 0.0, repos, &e, 0.0, &r);
        assert!(sec >= 36.5, "{sec}");
        // Trempé à -40 °C, il refroidit : plus d'un demi-degré en dix minutes.
        let trempe = cible(-40.0, 0.0, repos, &e, 1.0, &r);
        assert!(trempe < 34.0, "{trempe}");
        let apres = pas(37.0, trempe, &e, 1.0, 600.0, false, &r);
        assert!(37.0 - apres > 0.5, "{apres}");
        // En été, trop couvert : le corps chauffe, plus d'un demi-degré en dix minutes.
        let ete = cible(30.0, 0.0, repos, &e, 0.0, &r);
        assert!(ete > 38.0, "{ete}");
        let apres = pas(37.0, ete, &e, 0.0, 600.0, false, &r);
        assert!(apres - 37.0 > 0.5, "{apres}");
    }

    #[test]
    fn une_temperature_non_finie_est_un_etat_neutre() {
        let r = Reglages::default();
        assert_eq!(etat(f32::NAN, &r, false), EtatCorps::Normal);
        assert_eq!(etat(f32::INFINITY, &r, true), EtatCorps::Normal);
        assert_eq!(etat(f32::NEG_INFINITY, &r, false), EtatCorps::Normal);
    }

    #[test]
    fn l_homeostasie_suit_les_seuils_reglés() {
        let eq = Equipement::default();
        // Seuils élargis : à 36,2 °C, le corps revient vers 37 °C plus vite que la seule cible.
        let r = Reglages { seuil_frissons: 36.0, seuil_chaud: 38.0, ..Reglages::default() };
        let sans = pas(36.2, 36.2, &eq, 0.0, 60.0, false, &r);
        let avec = pas(36.2, 36.2, &eq, 0.0, 60.0, true, &r);
        assert!(avec > sans, "{avec} > {sans}");
        // Seuils par défaut : 36,2 °C est hors de la plage, rien ne bouge.
        let d = Reglages::default();
        assert_eq!(pas(36.2, 36.2, &eq, 0.0, 60.0, true, &d), pas(36.2, 36.2, &eq, 0.0, 60.0, false, &d));
    }

    #[test]
    fn une_tenue_de_fourrure_seche_rend_l_hiver_vivable() {
        let r = r();
        let fourrure = Equipement { isolation: 8.0, ..Equipement::default() };
        // Par -5 °C ressentis, la fourrure sèche garde la cible à 37 °C ; trempée ou sans elle, non (O6).
        assert_eq!(cible(-5.0, 0.0, Activite::default(), &fourrure, 0.0, &r), 37.0);
        assert!(cible(-5.0, 0.0, Activite::default(), &fourrure, 1.0, &r) < 36.0);
        assert!(cible(-5.0, 0.0, Activite::default(), &Equipement::default(), 0.0, &r) < 35.0);
    }

    #[test]
    fn quatre_pieces_de_fer_pesent_plus_qu_une() {
        let r = r();
        let un = Equipement { ventilation: -1.0, ..Equipement::default() };
        let quatre = Equipement { ventilation: -4.0, ..Equipement::default() };
        let a = cible(30.0, 0.0, Activite::default(), &un, 0.0, &r);
        let b = cible(30.0, 0.0, Activite::default(), &quatre, 0.0, &r);
        assert!(b > a, "point 2 : {a} {b}");
    }

    #[test]
    fn la_pluie_trempe_en_quarante_secondes_et_le_vent_seche() {
        let pluie = Sechage { pluie_a_decouvert: true, ..Sechage::default() };
        assert!((mouillure(0.0, &pluie, 0.0, 40.0) - 1.0).abs() < 1e-4);
        assert!(mouillure(0.0, &pluie, 0.0, 20.0) < 0.6);
        let calme = Sechage { t_amb: 15.0, humidite: 0.5, ..Sechage::default() };
        let vent = Sechage { vent_kmh: 25.0, ..calme };
        assert!(mouillure(0.5, &vent, 0.0, 10.0) < mouillure(0.5, &calme, 0.0, 10.0));
    }
}