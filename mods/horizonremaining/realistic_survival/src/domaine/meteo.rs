//! Météo du mod (§7.6) : un état par jour, du vent, des vagues de chaleur et de froid.
//!
//! Tout se tire d'une graine et du numéro de jour : le serveur et chaque client calculent la même
//! météo sans rien échanger d'autre que la graine.
//!
//! Sous les tropiques (famille `Tropicale`), la pluie ne se tire pas : une averse chaque jour à 18 h
//! et la mousson de la seconde moitié de l'été (`pleut_ici`, la seule règle « il pleut ici »).

use super::reglages::Reglages;
use super::saisons::{Date, Famille, Saison};

/// Générateur SplitMix64 : petit, rapide et suffisant pour la météo.
#[derive(Clone, Copy, Debug)]
pub struct Hasard(u64);

impl Hasard {
    pub fn new(graine: u64) -> Hasard {
        Hasard(graine)
    }

    pub fn suivant(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Nombre de 0 (compris) à 1 (exclu).
    pub fn fraction(&mut self) -> f32 {
        (self.suivant() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn entre(&mut self, bas: f32, haut: f32) -> f32 {
        bas + (haut - bas) * self.fraction()
    }
}

fn melange(graine: u64, a: i64, b: u64) -> u64 {
    let mut h = Hasard::new(
        graine
            ^ (a as u64).wrapping_mul(0xA24B_AED4_963E_E407)
            ^ b.wrapping_mul(0x9FB2_1C65_1E98_DF25),
    );
    h.suivant()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ciel {
    /// Beau, sec, nuits froides.
    Anticyclone,
    /// Pluie et vent.
    Depression,
    /// Front orageux, surtout l'été.
    Orage,
    /// Brouillard, surtout les matins d'automne.
    Brouillard,
}

impl Ciel {
    pub fn nom(self) -> &'static str {
        match self {
            Ciel::Anticyclone => "beau temps",
            Ciel::Depression => "pluie et vent",
            Ciel::Orage => "orage",
            Ciel::Brouillard => "brouillard",
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn depuis_code(c: u8) -> Ciel {
        match c {
            1 => Ciel::Depression,
            2 => Ciel::Orage,
            3 => Ciel::Brouillard,
            _ => Ciel::Anticyclone,
        }
    }

    pub fn pleut(self) -> bool {
        matches!(self, Ciel::Depression | Ciel::Orage)
    }

    pub fn couvert(self) -> bool {
        !matches!(self, Ciel::Anticyclone)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeteoJour {
    pub ciel: Ciel,
    /// Vent moyen du jour, en km/h.
    pub vent_moyen: f32,
    /// Direction du vent, en degrés.
    pub direction: f32,
    /// Décalage de température d'une vague de chaleur (>0) ou de froid (<0), sinon 0.
    pub vague: f32,
    /// Vrai si une vague commence demain (annonce de la veille).
    pub vague_demain: bool,
}

impl Default for MeteoJour {
    fn default() -> Self {
        MeteoJour {
            ciel: Ciel::Anticyclone,
            vent_moyen: 8.0,
            direction: 0.0,
            vague: 0.0,
            vague_demain: false,
        }
    }
}

/// Une vague de chaleur ou de froid : au plus une par saison, de 2 à 5 jours.
fn vague_de_la_saison(
    graine: u64,
    annee: i64,
    saison: Saison,
    jps: u32,
) -> Option<(u32, u32, f32)> {
    let mut h = Hasard::new(melange(graine, annee, 0x5741_5645 + saison.index() as u64));
    let probabilite = match saison {
        Saison::Ete | Saison::Hiver => 0.6,
        _ => 0.25,
    };
    if h.fraction() >= probabilite {
        return None;
    }
    let duree = 2 + (h.fraction() * 4.0) as u32;
    let duree = duree.min(jps.max(1));
    let debut = (h.fraction() * (jps.saturating_sub(duree) + 1) as f32) as u32;
    // Écarts aux normales des vagues réelles : canicule d'août 2003 +10 °C, vague de froid de
    // février 2012 -10 à -12 °C.
    let intensite = match saison {
        Saison::Ete => h.entre(5.0, 9.0),
        Saison::Hiver => -h.entre(6.0, 11.0),
        // Au printemps et à l'automne, une vague plus douce, d'un sens ou de l'autre.
        _ => {
            if h.fraction() < 0.5 {
                h.entre(3.0, 6.0)
            } else {
                -h.entre(3.0, 6.0)
            }
        }
    };
    Some((debut, duree, intensite))
}

fn vague_du_jour(graine: u64, date: &Date) -> f32 {
    match vague_de_la_saison(graine, date.annee, date.saison, date.jours_par_saison) {
        Some((debut, duree, intensite))
            if date.jour_saison >= debut && date.jour_saison < debut + duree =>
        {
            intensite
        }
        _ => 0.0,
    }
}

/// Tire la météo du jour, commune à tout le monde (hors tropiques, `pleut_ici`). `demain` est la
/// date du lendemain, pour l'annonce des vagues.
pub fn du_jour(graine: u64, date: &Date, demain: &Date) -> MeteoJour {
    let mut h = Hasard::new(melange(graine, date.jour, 0x4D45_5445));
    // Probabilités : beau, dépression, orage, brouillard.
    let (beau, dep, orage) = match date.saison {
        Saison::Printemps => (0.45, 0.35, 0.10),
        Saison::Ete => (0.55, 0.15, 0.22),
        Saison::Automne => (0.35, 0.35, 0.05),
        Saison::Hiver => (0.45, 0.40, 0.02),
    };
    // La saison humide des tropiques ne passe plus par ce tirage : `pleut_ici` (lot « amplitudes »).
    let pluie = dep + orage;
    let tirage = h.fraction();
    let ciel = if tirage < beau {
        Ciel::Anticyclone
    } else if tirage < beau + dep {
        Ciel::Depression
    } else if tirage < beau + pluie {
        Ciel::Orage
    } else {
        Ciel::Brouillard
    };
    // Vent moyen à 10 m, en km/h : 10 à 20 un jour ordinaire en plaine française ; les rafales
    // d'une tempête ne sont pas un vent moyen.
    let base = match ciel {
        Ciel::Anticyclone => h.entre(3.0, 15.0),
        Ciel::Depression => h.entre(15.0, 35.0),
        Ciel::Orage => h.entre(10.0, 40.0),
        Ciel::Brouillard => h.entre(0.0, 6.0),
    };
    let saisonnier = if date.saison == Saison::Hiver || date.saison == Saison::Automne {
        1.2
    } else {
        1.0
    };
    let vent_moyen = (base * saisonnier).min(60.0);
    let direction = h.entre(0.0, 360.0);
    let vague = vague_du_jour(graine, date);
    let vague_demain = vague == 0.0 && vague_du_jour(graine, demain) != 0.0;
    MeteoJour {
        ciel,
        vent_moyen,
        direction,
        vague,
        vague_demain,
    }
}

/// Vent à un moment de la journée (0 à 1) et à une altitude, en km/h : lissé sur la journée,
/// plus fort l'après-midi et de 50 % au-dessus de Y 120.
pub fn vent(meteo: &MeteoJour, fraction_jour: f32, y: f64) -> f32 {
    let houle = 1.0 + 0.25 * ((fraction_jour - 0.35) * std::f32::consts::TAU).sin();
    let altitude = if y > 120.0 { 1.5 } else { 1.0 };
    (meteo.vent_moyen * houle * altitude).clamp(0.0, 60.0 * 1.5)
}

/// Ce qui tombe sur un lieu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Precipitation {
    pub pluie: bool,
    pub orage: bool,
}

/// L'averse des tropiques, chaque jour, à l'horloge du mod (de 18 h à 19 h, `CielDuJour::heure_horloge`).
pub const AVERSE_TROPICALE: (f32, f32) = (18.0, 19.0);
/// La pluie des jours de mousson (de 12 h à 22 h), et son orage (de 16 h à 19 h), à l'horloge.
pub const MOUSSON_PLUIE: (f32, f32) = (12.0, 22.0);
pub const MOUSSON_ORAGE: (f32, f32) = (16.0, 19.0);
/// Les créneaux des tropiques, pour les tests et l'annonce.
pub const CRENEAUX_TROPICAUX: [(f32, f32); 3] = [AVERSE_TROPICALE, MOUSSON_PLUIE, MOUSSON_ORAGE];
/// Montée et descente d'une averse, à l'image et sur l'air : dix minutes de jeu.
pub const RAMPE_AVERSE: f32 = 10.0 / 60.0;

/// Premier jour de la mousson dans l'été, compté à partir de 0 : la seconde moitié de l'été. La
/// seule borne de la mousson (revue F9) : `en_mousson` et `jours_de_mousson` la lisent.
fn debut_mousson(jours_par_saison: u32) -> u32 {
    jours_par_saison.clamp(1, 10_000) / 2
}

/// Jour de mousson : la seconde moitié de l'été (14 jours sur 28, rapportés à la longueur des
/// saisons ; une saison d'un jour est toute en mousson). Choix de Claude du 16/12/2026, à valider
/// par Kolann (« une période de mousson »). Saisons coupées, la date est une fin de printemps fixe
/// (`saisons::date_effective`) : pas de mousson.
pub fn en_mousson(date: &Date) -> bool {
    date.saison == Saison::Ete && date.jour_saison >= debut_mousson(date.jours_par_saison)
}

/// Premier et dernier jour de la mousson dans l'été, comptés à partir de 1.
pub fn jours_de_mousson(jours_par_saison: u32) -> (u32, u32) {
    (debut_mousson(jours_par_saison) + 1, jours_par_saison.clamp(1, 10_000))
}

/// La mousson commence-t-elle le lendemain de `date` ?
pub fn mousson_demain(date: &Date, demain: &Date) -> bool {
    !en_mousson(date) && en_mousson(demain)
}

/// L'heure tombe-t-elle dans le créneau `[debut, fin[` ?
fn dans(heure: f32, (debut, fin): (f32, f32)) -> bool {
    heure.is_finite() && (debut..fin).contains(&heure.rem_euclid(24.0))
}

/// Intensité dans un créneau, de 0 à 1 : montée et descente de `RAMPE_AVERSE` à ses bords.
fn intensite(heure: f32, (debut, fin): (f32, f32)) -> f32 {
    if !dans(heure, (debut, fin)) {
        return 0.0;
    }
    let h = heure.rem_euclid(24.0);
    ((h - debut) / RAMPE_AVERSE).min((fin - h) / RAMPE_AVERSE).clamp(0.0, 1.0)
}

/// Force de la pluie et de l'orage des tropiques, de 0 à 1, à l'heure d'horloge `horloge` du jour
/// `date` : l'averse, ou la mousson et son orage, avec leur montée et leur descente. Le client la
/// lit quand le serveur lui dit que la règle des tropiques vaut chez lui (`EtatJoueur::tropiques`).
pub fn intensites_tropicales(date: &Date, horloge: f32) -> (f32, f32) {
    if en_mousson(date) {
        (intensite(horloge, MOUSSON_PLUIE), intensite(horloge, MOUSSON_ORAGE))
    } else {
        (intensite(horloge, AVERSE_TROPICALE), 0.0)
    }
}

/// La règle des tropiques vaut-elle ici ? Famille tropicale et module Météo allumé ; sans lui, le
/// temps est celui du jeu partout.
pub fn tropiques(famille: Famille, r: &Reglages) -> bool {
    famille == Famille::Tropicale && r.modules.meteo
}

/// Le temps d'un lieu à une heure : force de la pluie et de l'orage, part du ciel couverte, de 0 à 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TempsIci {
    pub pluie: f32,
    pub orage: f32,
    pub couvert: f32,
}

impl TempsIci {
    /// Il pleut, il tonne : dès que la force dépasse 0 (début de la montée d'une averse).
    pub fn precipitation(self) -> Precipitation {
        Precipitation { pluie: self.pluie > 0.0, orage: self.orage > 0.0 }
    }
}

/// Couvert et pluie ici : la seule règle (air, chaleur des pièces et sa moyenne du jour, soleil,
/// neige du sol, mouillure, cultures, séchoir, HUD, `/survie meteo` ; revue F3, F4, F7, S6, F12).
///
/// Hors des tropiques : la pluie du jeu, `globale`, telle que l'appelant l'a lue (pluie du monde,
/// biome qui la reçoit, ciel au-dessus du point s'il le demande), et le ciel couvert des nuages du
/// jour (`ciel_du_jour`, module Météo) ou de cette pluie.
///
/// Sous les tropiques, ni tirage ni graine : la date et l'heure d'horloge `horloge` du mod suffisent
/// (`CielDuJour::heure_horloge`, celle que montre `/survie jour`). La pluie et l'orage prennent la
/// force de l'image, montée et descente comprises ; `a_decouvert` faux (sous un toit, sous terre)
/// : rien ne tombe, mais le ciel reste couvert. Choix de Claude du 16/12/2026, à valider par Kolann
/// (« pour les tropiques gère la pluie de manière déterministe, tous les jour à 18h + une période de
/// mousson ») : la météo commune ne s'y applique plus, ni au beau ni à la pluie.
pub fn temps_ici(
    famille: Famille,
    date: &Date,
    horloge: f32,
    globale: Precipitation,
    ciel_du_jour: Ciel,
    a_decouvert: bool,
    r: &Reglages,
) -> TempsIci {
    if famille.seche() && r.modules.meteo {
        // Désert, badlands et savane (`Famille::seche`) : jamais de pluie ni de neige, comme dans le
        // jeu de base. Une rivière ou une plage de ces terres, que le jeu arrose, y passe par
        // `climat::famille_du_lieu`.
        let nuages = ciel_du_jour.couvert();
        return TempsIci { pluie: 0.0, orage: 0.0, couvert: if nuages { 1.0 } else { 0.0 } };
    }
    if !tropiques(famille, r) {
        let pluie = if globale.pluie { 1.0 } else { 0.0 };
        let orage = if globale.pluie && globale.orage { 1.0 } else { 0.0 };
        let nuages = r.modules.meteo && ciel_du_jour.couvert();
        return TempsIci { pluie, orage, couvert: if nuages { 1.0 } else { pluie } };
    }
    let (pluie, orage) = intensites_tropicales(date, horloge);
    let tombe = if a_decouvert { 1.0 } else { 0.0 };
    TempsIci { pluie: pluie * tombe, orage: orage * tombe, couvert: pluie }
}

/// Il pleut ici, oui ou non : `temps_ici` sans les nuages.
pub fn pleut_ici(
    famille: Famille,
    date: &Date,
    horloge: f32,
    globale: Precipitation,
    a_decouvert: bool,
    r: &Reglages,
) -> Precipitation {
    temps_ici(famille, date, horloge, globale, Ciel::Anticyclone, a_decouvert, r).precipitation()
}

/// Le ciel du lieu, pour le HUD, la lumière et les sons : celui du jour, ou, sous les tropiques,
/// celui de l'heure (`temps_ici` : orage, pluie ou beau temps).
pub fn ciel_ici(famille: Famille, date: &Date, horloge: f32, globale: Ciel, r: &Reglages) -> Ciel {
    if !tropiques(famille, r) {
        return globale;
    }
    let t = temps_ici(famille, date, horloge, Precipitation::default(), globale, true, r);
    if t.orage > 0.0 {
        Ciel::Orage
    } else if t.pluie > 0.0 {
        Ciel::Depression
    } else {
        Ciel::Anticyclone
    }
}

/// Une ligne de message du mod : sa clé (`message.realistic_survival.<clé>`, textes dans
/// `outils/contenu.py`) et ses valeurs.
pub type Ligne = (&'static str, Vec<String>);

/// Ce que `/survie meteo` annonce sous les tropiques le jour `date` (revue E3, E4, E12) : l'averse
/// de 18 h, ou la mousson et ses heures, et les jours de la mousson. `saisons` : le module Saisons
/// est allumé ; coupé, il n'y a pas de mousson et l'annonce n'en parle pas.
pub fn annonce_tropicale(date: &Date, demain: &Date, saisons: bool) -> Vec<Ligne> {
    let mut l = Vec::new();
    if saisons && en_mousson(date) {
        l.push(("tropiques_mousson", heures_de_mousson()));
    } else {
        l.push(("tropiques_averse", heures(AVERSE_TROPICALE)));
    }
    if saisons {
        let (debut, fin) = jours_de_mousson(date.jours_par_saison);
        if debut == fin {
            l.push(("tropiques_mousson_jour", vec![debut.to_string()]));
        } else {
            l.push(("tropiques_mousson_jours", vec![debut.to_string(), fin.to_string()]));
        }
        if mousson_demain(date, demain) {
            l.push(annonce_mousson_demain());
        }
    }
    l
}

/// Les heures d'un créneau, en texte : « 18 », « 19 ».
fn heures(c: (f32, f32)) -> Vec<String> {
    vec![format!("{}", c.0 as u32), format!("{}", c.1 as u32)]
}

/// Les heures de la pluie puis de l'orage de la mousson.
fn heures_de_mousson() -> Vec<String> {
    let mut v = heures(MOUSSON_PLUIE);
    v.extend(heures(MOUSSON_ORAGE));
    v
}

/// « La mousson commence demain : pluie de 12 h à 22 h, orage de 16 h à 19 h » : dans `/survie
/// meteo` et, la veille, aux joueurs qui sont sous les tropiques (revue E5).
pub fn annonce_mousson_demain() -> Ligne {
    ("tropiques_mousson_demain", heures_de_mousson())
}

/// Tendance du baromètre pour le lendemain, de 0 (tempête) à 15 (beau fixe).
pub fn barometre(demain: &MeteoJour) -> u8 {
    match demain.ciel {
        Ciel::Orage => 2,
        Ciel::Depression => 5,
        Ciel::Brouillard => 9,
        Ciel::Anticyclone => 14,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::saisons::date;

    #[test]
    fn la_meteo_est_la_meme_pour_une_meme_graine() {
        let d = date(40, 0.0, 28);
        let d2 = date(41, 0.0, 28);
        assert_eq!(du_jour(7, &d, &d2), du_jour(7, &d, &d2));
    }

    #[test]
    fn le_vent_reste_dans_ses_bornes() {
        for j in 0..500 {
            let m = du_jour(99, &date(j, 0.0, 28), &date(j + 1, 0.0, 28));
            assert!((0.0..=60.0).contains(&m.vent_moyen));
            for f in [0.0, 0.3, 0.6, 0.9] {
                assert!(vent(&m, f, 200.0) <= 90.0);
            }
        }
    }

    #[test]
    fn une_vague_dure_de_2_a_5_jours_et_une_fois_par_saison_au_plus() {
        for graine in 0..50u64 {
            for s in 0..4u32 {
                let mut jours = 0;
                for j in 0..28 {
                    let d = date(s as i64 * 28 + j, 0.0, 28);
                    if vague_du_jour(graine, &d) != 0.0 {
                        jours += 1;
                    }
                }
                assert!(
                    jours == 0 || (2..=5).contains(&jours),
                    "graine {graine} saison {s} : {jours} jours"
                );
            }
        }
    }

    #[test]
    fn les_vagues_d_hiver_sont_froides() {
        for graine in 0..50u64 {
            if let Some((_, _, i)) = vague_de_la_saison(graine, 0, Saison::Hiver, 28) {
                assert!((-11.0..=-6.0).contains(&i));
            }
        }
    }

    fn reglages() -> Reglages {
        Reglages::default()
    }

    const SEC: Precipitation = Precipitation { pluie: false, orage: false };
    const PLUIE: Precipitation = Precipitation { pluie: true, orage: false };

    #[test]
    fn sous_les_tropiques_il_pleut_chaque_jour_de_18_a_19_heures() {
        let r = reglages();
        // Un jour de printemps et un jour de saison sèche (hiver) : l'averse seule.
        for jour in [3, 90] {
            let d = date(jour, 0.0, 28);
            assert!(!en_mousson(&d));
            for (heure, pluie) in [(17.9, false), (18.0, false), (18.01, true), (18.5, true), (18.99, true), (19.0, false), (12.0, false), (3.0, false)] {
                let p = pleut_ici(Famille::Tropicale, &d, heure, SEC, true, &r);
                assert_eq!(p, Precipitation { pluie, orage: false }, "jour {jour}, {heure} h");
            }
            // La météo commune ne s'y applique plus : ni sa pluie, ni son beau temps.
            assert_eq!(pleut_ici(Famille::Tropicale, &d, 10.0, PLUIE, true, &r), SEC);
            // Sous un toit, rien ne tombe, mais le ciel reste couvert.
            assert_eq!(pleut_ici(Famille::Tropicale, &d, 18.5, SEC, false, &r), SEC);
            let abrite = temps_ici(Famille::Tropicale, &d, 18.5, SEC, Ciel::Anticyclone, false, &r);
            assert_eq!(abrite, TempsIci { pluie: 0.0, orage: 0.0, couvert: 1.0 });
        }
    }

    #[test]
    fn aucun_creneau_ne_traverse_le_lever_ni_minuit() {
        // Les créneaux sont à l'heure d'horloge ; le jour du calendrier change au lever (tic 0). Un
        // créneau qui traverserait un lever de l'année ou minuit couperait une averse en deux jours.
        let reglage = crate::domaine::jour::ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };
        for (debut, fin) in CRENEAUX_TROPICAUX {
            assert!(debut < fin && fin <= 24.0, "{debut} {fin}");
            assert!(!(debut..fin).contains(&6.0), "{debut} {fin}");
            for jour in 0..112 {
                let ciel = crate::domaine::jour::CielDuJour::du_jour(jour, &reglage);
                assert!(ciel.lever() < debut, "jour {jour} : lever à {}", ciel.lever());
            }
        }
    }

    #[test]
    fn la_mousson_est_la_seconde_moitie_de_l_ete() {
        // Été : jours 28 à 55 ; mousson du 15e au 28e jour de l'été (jours 42 à 55).
        assert!(!en_mousson(&date(41, 0.0, 28)));
        assert!(en_mousson(&date(42, 0.0, 28)));
        assert!(en_mousson(&date(55, 0.9, 28)));
        assert!(!en_mousson(&date(56, 0.0, 28)));
        assert_eq!((28..56).filter(|&j| en_mousson(&date(j, 0.0, 28))).count(), 14);
        assert_eq!(jours_de_mousson(28), (15, 28));
        assert!(mousson_demain(&date(41, 0.0, 28), &date(42, 0.0, 28)));
        assert!(!mousson_demain(&date(42, 0.0, 28), &date(43, 0.0, 28)));
        // Rapportée à la longueur des saisons, et jamais vide.
        assert_eq!((10..20).filter(|&j| en_mousson(&date(j, 0.0, 10))).count(), 5);
        assert_eq!(jours_de_mousson(10), (6, 10));
        assert!(en_mousson(&date(1, 0.0, 1)));
        assert_eq!(jours_de_mousson(1), (1, 1));
        // Saisons de 2 et de 3 jours (revue F13) : le dernier jour, ou les deux derniers.
        assert_eq!((2..4).filter(|&j| en_mousson(&date(j, 0.0, 2))).collect::<Vec<_>>(), vec![3]);
        assert_eq!(jours_de_mousson(2), (2, 2));
        assert_eq!((3..6).filter(|&j| en_mousson(&date(j, 0.0, 3))).collect::<Vec<_>>(), vec![4, 5]);
        assert_eq!(jours_de_mousson(3), (2, 3));
        // `jours_de_mousson` et `en_mousson` disent la même chose, pour toute longueur.
        for jps in 1..40u32 {
            let (debut, fin) = jours_de_mousson(jps);
            for j in 0..jps {
                let d = date(jps as i64 + j as i64, 0.0, jps);
                assert_eq!(en_mousson(&d), (debut..=fin).contains(&(j + 1)), "jps {jps}, jour {j}");
            }
        }
        let r = reglages();
        let d = date(45, 0.0, 28);
        let ici = |h: f32| pleut_ici(Famille::Tropicale, &d, h, SEC, true, &r);
        assert_eq!(ici(11.9), SEC);
        assert_eq!(ici(12.1), PLUIE);
        assert_eq!(ici(16.1), Precipitation { pluie: true, orage: true });
        assert_eq!(ici(18.8), Precipitation { pluie: true, orage: true });
        assert_eq!(ici(19.0), PLUIE);
        assert_eq!(ici(21.8), PLUIE);
        assert_eq!(ici(22.0), SEC);
        assert_eq!(ciel_ici(Famille::Tropicale, &d, 17.0, Ciel::Anticyclone, &r), Ciel::Orage);
        assert_eq!(ciel_ici(Famille::Tropicale, &d, 13.0, Ciel::Anticyclone, &r), Ciel::Depression);
        assert_eq!(ciel_ici(Famille::Tropicale, &d, 8.0, Ciel::Orage, &r), Ciel::Anticyclone);
    }

    #[test]
    fn hors_des_tropiques_ou_sans_meteo_la_pluie_est_celle_du_jeu() {
        let r = reglages();
        let d = date(45, 0.0, 28);
        for f in [Famille::Temperee, Famille::Froide, Famille::Ocean, Famille::Nether] {
            assert_eq!(pleut_ici(f, &d, 18.5, SEC, true, &r), SEC);
            assert_eq!(pleut_ici(f, &d, 10.0, PLUIE, true, &r), PLUIE);
            assert_eq!(ciel_ici(f, &d, 18.5, Ciel::Brouillard, &r), Ciel::Brouillard);
            assert!(!tropiques(f, &r));
            // Les nuages du jour couvrent sans mouiller ; la pluie couvre.
            assert_eq!(temps_ici(f, &d, 10.0, SEC, Ciel::Brouillard, true, &r), TempsIci { pluie: 0.0, orage: 0.0, couvert: 1.0 });
            assert_eq!(temps_ici(f, &d, 10.0, PLUIE, Ciel::Anticyclone, true, &r), TempsIci { pluie: 1.0, orage: 0.0, couvert: 1.0 });
        }
        let mut sans = Reglages::default();
        sans.modules.meteo = false;
        assert!(!tropiques(Famille::Tropicale, &sans));
        assert_eq!(pleut_ici(Famille::Tropicale, &d, 10.0, PLUIE, true, &sans), PLUIE);
        assert_eq!(pleut_ici(Famille::Tropicale, &d, 18.5, SEC, true, &sans), SEC);
        // Sans météo, les nuages tirés ne comptent pas.
        assert_eq!(temps_ici(Famille::Temperee, &d, 10.0, SEC, Ciel::Depression, true, &sans).couvert, 0.0);
        // Une heure illisible ne fait pas pleuvoir.
        assert_eq!(pleut_ici(Famille::Tropicale, &d, f32::NAN, SEC, true, &r), SEC);
    }

    #[test]
    fn au_desert_il_ne_pleut_jamais_meme_quand_le_jeu_arrose() {
        // Retour en jeu du 16/12/2026 : « il pleut dans un village du désert » (une rivière du
        // désert, que le jeu arrose, suit la famille aride, `climat::famille_du_lieu`).
        let r = reglages();
        let d = date(45, 0.0, 28);
        for h in [0.0, 10.0, 18.5] {
            assert_eq!(pleut_ici(Famille::Aride, &d, h, PLUIE, true, &r), SEC);
            let orage = Precipitation { pluie: true, orage: true };
            assert_eq!(pleut_ici(Famille::Aride, &d, h, orage, true, &r), SEC);
        }
        // Les nuages du jour passent, sans pluie.
        assert_eq!(temps_ici(Famille::Aride, &d, 10.0, PLUIE, Ciel::Depression, true, &r), TempsIci { pluie: 0.0, orage: 0.0, couvert: 1.0 });
        assert_eq!(ciel_ici(Famille::Aride, &d, 10.0, Ciel::Orage, &r), Ciel::Orage);
        // Module Météo coupé : le temps du jeu partout.
        let mut sans = Reglages::default();
        sans.modules.meteo = false;
        assert_eq!(pleut_ici(Famille::Aride, &d, 10.0, PLUIE, true, &sans), PLUIE);
    }

    #[test]
    fn la_savane_est_seche_sans_averse_ni_mousson() {
        // Décision de Kolann du 16/12/2026 : « on oublie la pluie en savane c'est un endroit sec
        // aussi ». Ni l'averse de 18 h, ni la mousson (jour 45), ni la pluie du monde.
        let r = reglages();
        assert!(!tropiques(Famille::Savane, &r));
        for jour in [30, 45] {
            let d = date(jour, 0.0, 28);
            for h in [10.0, 13.0, 17.0, 18.5] {
                assert_eq!(pleut_ici(Famille::Savane, &d, h, SEC, true, &r), SEC, "jour {jour}, {h} h");
                assert_eq!(pleut_ici(Famille::Savane, &d, h, PLUIE, true, &r), SEC, "jour {jour}, {h} h");
                // La jungle garde son averse et sa mousson.
                if h == 18.5 || (jour == 45 && h == 13.0) {
                    assert!(pleut_ici(Famille::Tropicale, &d, h, SEC, true, &r).pluie, "jungle jour {jour}, {h} h");
                }
            }
            // Le ciel est celui du jour, comme au désert.
            assert_eq!(ciel_ici(Famille::Savane, &d, 18.5, Ciel::Anticyclone, &r), Ciel::Anticyclone);
        }
    }

    #[test]
    fn l_averse_monte_et_descend_en_dix_minutes() {
        let d = date(3, 0.0, 28);
        let image = |h: f32| intensites_tropicales(&d, h);
        assert_eq!(image(17.5), (0.0, 0.0));
        assert!((image(18.0 + RAMPE_AVERSE / 2.0).0 - 0.5).abs() < 1e-3);
        assert_eq!(image(18.5), (1.0, 0.0));
        assert!((image(19.0 - RAMPE_AVERSE / 4.0).0 - 0.25).abs() < 1e-3);
        assert_eq!(image(19.0), (0.0, 0.0));
        let mousson = date(50, 0.0, 28);
        assert_eq!(intensites_tropicales(&mousson, 17.0), (1.0, 1.0));
        // L'air suit la même force que l'image (revue C) : pas de saut à 18 h.
        let r = reglages();
        let t = temps_ici(Famille::Tropicale, &d, 18.0 + RAMPE_AVERSE / 2.0, SEC, Ciel::Anticyclone, true, &r);
        assert!((t.pluie - 0.5).abs() < 1e-3 && (t.couvert - 0.5).abs() < 1e-3);
    }

    #[test]
    fn la_commande_annonce_l_averse_et_la_mousson() {
        let cles = |l: Vec<Ligne>| l.into_iter().map(|(c, v)| format!("{c} {}", v.join(" "))).collect::<Vec<_>>();
        assert_eq!(
            cles(annonce_tropicale(&date(3, 0.0, 28), &date(4, 0.0, 28), true)),
            vec!["tropiques_averse 18 19", "tropiques_mousson_jours 15 28"]
        );
        assert_eq!(
            cles(annonce_tropicale(&date(45, 0.0, 28), &date(46, 0.0, 28), true)),
            vec!["tropiques_mousson 12 22 16 19", "tropiques_mousson_jours 15 28"]
        );
        assert_eq!(
            cles(annonce_tropicale(&date(41, 0.0, 28), &date(42, 0.0, 28), true)),
            vec!["tropiques_averse 18 19", "tropiques_mousson_jours 15 28", "tropiques_mousson_demain 12 22 16 19"]
        );
        // Une saison d'un jour : « le jour 1 », et non « du 1er au 1er ».
        assert_eq!(
            cles(annonce_tropicale(&date(2, 0.0, 1), &date(3, 0.0, 1), true)),
            vec!["tropiques_averse 18 19", "tropiques_mousson_jour 1"]
        );
        // Saisons coupées : pas de mousson, même un jour d'été.
        assert_eq!(cles(annonce_tropicale(&date(45, 0.0, 28), &date(46, 0.0, 28), false)), vec!["tropiques_averse 18 19"]);
    }
}
