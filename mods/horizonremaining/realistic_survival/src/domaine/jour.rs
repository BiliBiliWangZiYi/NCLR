//! Jour des saisons (§7, durée du jour et lumière) : la seule règle du lever et du coucher.
//!
//! Le jeu pilote la journée par l'horloge de l'Overworld : `day_time` 0 au lever, 6 000 à midi,
//! 12 000 au coucher, 18 000 à minuit, et ses timelines (lumière du ciel, monstres qui brûlent,
//! abeilles, fermiers, lits, fleurs-œil, grinceur) suivent cette horloge. Le mod ne réécrit rien de
//! tout cela : il fait **avancer l'horloge plus ou moins vite** (`/time rate`) pour que les 12 000
//! tics du jour du jeu durent la vraie durée du jour, et les 12 000 de la nuit le reste des 24 h.
//! Une journée entière dure toujours 24 000 tics : le calendrier ne bouge pas.
//!
//! Deux heures se lisent donc :
//! - l'**heure solaire** du mod (`ambiance::ticks_vers_heure`) : 6 h au lever réel, 12 h à midi,
//!   18 h au coucher réel. C'est elle que lisent le climat (`climat::de_jour`, le soleil), les
//!   cultures, le chauffage et la neige : leur jour est le vrai jour ;
//! - l'**heure d'horloge** (`heure_horloge`) : celle qu'on lirait à une montre, lever à 4 h 07 au
//!   solstice d'été, 7 h 41 au solstice d'hiver. C'est elle qu'on montre au joueur et qui place le
//!   soleil dessiné.
//!
//! La vitesse de l'horloge est lisse : 1 / (1 + k cos φ), φ l'angle du jour du jeu compté depuis
//! midi. Elle vaut 1 au lever et au coucher, moins à midi l'été (le jour s'étire), plus la nuit. Le
//! temps réel écoulé se lit par `reel_depuis_lever`, son intégrale exacte.
//!
//! Astronomie simple, latitude 46° (France) : déclinaison du soleil sinusoïdale sur l'année du mod,
//! solstice d'été au cœur de l'été, d'hiver au cœur de l'hiver, équinoxes au cœur du printemps et de
//! l'automne. Lever et coucher au bord supérieur du disque, réfraction comprise (-0,833°).
//!
//! Le ciel d'un jour est **figé du lever au lever suivant** (D4 de la revue) : la date est prise au
//! milieu du jour, et l'adaptateur ne le recalcule qu'au lever, où la vitesse vaut 1 ; un réglage
//! changé prend effet au lever suivant. Pour le dessin seulement, la déclinaison glisse pendant la
//! nuit vers celle du lendemain (`dessine`).

use std::f64::consts::PI;

use super::ambiance;
use super::reglages::Reglages;
use super::saisons;

/// Latitude du monde, en degrés (France moyenne).
pub const LATITUDE: f32 = 46.0;
/// Inclinaison de l'axe de la Terre, en degrés.
pub const OBLIQUITE: f32 = 23.44;
/// Hauteur du centre du soleil au lever et au coucher : demi-disque et réfraction.
pub const HAUTEUR_LEVER: f32 = -0.833;
/// Tics d'une journée entière.
pub const TICS_PAR_JOUR: i64 = 24_000;
/// Durée du jour bornée (heures) : la vitesse de l'horloge reste positive et finie.
const DUREE_MIN: f32 = 6.0;
const DUREE_MAX: f32 = 18.0;

/// Ce qui règle le ciel d'un jour, gardé avec lui (le serveur l'envoie au client, D5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReglageJour {
    /// Le jour des saisons agit (`Modules::jour_des_saisons`).
    pub actif: bool,
    /// Part de l'écart à 12 h gardée, de 0 (toujours 12 h) à 1 (vrai jour) ; `amplitude_jour`.
    pub amplitude: f32,
    pub jours_par_saison: u32,
}

impl ReglageJour {
    /// Le jour du jeu, sans saisons.
    pub const DU_JEU: ReglageJour = ReglageJour { actif: false, amplitude: 1.0, jours_par_saison: 28 };

    pub fn de(r: &Reglages) -> ReglageJour {
        ReglageJour {
            actif: r.modules.jour_des_saisons(),
            amplitude: r.amplitude_jour,
            jours_par_saison: r.jours_par_saison,
        }
    }
}

/// Jour du monde qui contient `day_time` (le lever ouvre le jour). La seule règle de ce découpage.
pub fn jour_de(day_time: i64) -> i64 {
    day_time.div_euclid(TICS_PAR_JOUR)
}

/// Le ciel d'un jour : latitude, déclinaison du soleil et hauteur du lever. Fixé pour toute la
/// journée (date au milieu du jour), pour que l'horloge fasse ses 24 000 tics sans écart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CielDuJour {
    /// Degrés ; 0 pour le jour du jeu.
    pub latitude: f32,
    /// Déclinaison du soleil, degrés.
    pub declinaison: f32,
    /// Hauteur du soleil au lever, degrés.
    pub hauteur_lever: f32,
    /// Position dans l'année au début du jour (0 au premier jour du printemps), pour le ciel étoilé.
    pub position: f32,
}

impl CielDuJour {
    /// Le jour du jeu : 12 h de jour, soleil au zénith à midi, lever plein est.
    pub const DU_JEU: CielDuJour = CielDuJour { latitude: 0.0, declinaison: 0.0, hauteur_lever: 0.0, position: 0.125 };

    pub fn du_jeu() -> CielDuJour {
        CielDuJour::DU_JEU
    }

    /// Le ciel du jour `jour` du calendrier (décalage compris), date prise au milieu du jour.
    /// L'amplitude multiplie l'écart de la durée à 12 h : la déclinaison est celle qui donne cette
    /// durée, pour que le soleil dessiné se lève à l'heure du jour réglé.
    pub fn du_jour(jour: i64, reglage: &ReglageJour) -> CielDuJour {
        if !reglage.actif {
            return CielDuJour::du_jeu();
        }
        let position = saisons::date(jour, 0.5, reglage.jours_par_saison).position;
        let mut ciel = CielDuJour {
            latitude: LATITUDE,
            declinaison: declinaison(position),
            hauteur_lever: HAUTEUR_LEVER,
            position,
        };
        let a = if reglage.amplitude.is_finite() { reglage.amplitude.clamp(0.0, 1.0) } else { 1.0 };
        if a < 1.0 {
            let voulue = 12.0 + a * (ciel.duree() - 12.0);
            ciel.declinaison = declinaison_pour_duree(LATITUDE, HAUTEUR_LEVER, voulue);
        }
        ciel
    }

    /// Le ciel à dessiner à `day_time`, `self` étant le ciel du jour et `demain` celui du lendemain :
    /// le jour, celui du jour ; la nuit, la déclinaison, la position dans l'année et l'heure glissent
    /// vers celles du lendemain, pour que le soleil se lève sans saut. Rend le ciel et l'heure
    /// d'horloge à dessiner. Le dessin seulement : l'horloge et les règles gardent le ciel du jour.
    pub fn dessine(&self, demain: &CielDuJour, day_time: i64) -> (CielDuJour, f32) {
        let p = day_time.rem_euclid(TICS_PAR_JOUR) as f32;
        let heure = self.heure_horloge(day_time);
        if p < 12_000.0 || self == demain {
            return (*self, heure);
        }
        let t = (p - 12_000.0) / 12_000.0;
        let t = t * t * (3.0 - 2.0 * t);
        let mut c = *self;
        c.declinaison += (demain.declinaison - self.declinaison) * t;
        let ecart = (demain.position - self.position + 0.5).rem_euclid(1.0) - 0.5;
        c.position = (self.position + ecart * t).rem_euclid(1.0);
        let heure = (heure + (demain.lever() - self.lever()) * t).rem_euclid(24.0);
        (c, heure)
    }

    /// Durée du jour, en heures, du lever au coucher.
    pub fn duree(&self) -> f32 {
        let (phi, delta, h0) = (rad(self.latitude), rad(self.declinaison), rad(self.hauteur_lever));
        let cos_h0 = (h0.sin() - phi.sin() * delta.sin()) / (phi.cos() * delta.cos());
        let h0 = cos_h0.clamp(-1.0, 1.0).acos();
        ((2.0 * h0.to_degrees() / 15.0) as f32).clamp(DUREE_MIN, DUREE_MAX)
    }

    /// Heure d'horloge du lever (heure solaire vraie, midi à 12 h).
    pub fn lever(&self) -> f32 {
        12.0 - self.duree() / 2.0
    }

    /// Heure d'horloge du coucher.
    pub fn coucher(&self) -> f32 {
        12.0 + self.duree() / 2.0
    }

    /// Hauteur du soleil à midi, en degrés.
    pub fn hauteur_a_midi(&self) -> f32 {
        90.0 - (self.latitude - self.declinaison).abs()
    }

    /// Coefficient de la vitesse de l'horloge : (durée - 12) π / 24, de -0,79 à +0,79.
    fn k(&self) -> f64 {
        (self.duree() as f64 - 12.0) * PI / 24.0
    }

    /// Vitesse de l'horloge du jeu à `day_time` : tics du jeu par tic réel. Lisse, 1 au lever et au
    /// coucher ; le jour du jeu (`k = 0`) avance à 1.
    pub fn vitesse(&self, day_time: i64) -> f32 {
        let phi = angle_depuis_midi(day_time);
        (1.0 / (1.0 + self.k() * phi.cos())) as f32
    }

    /// Tics réels écoulés depuis le lever du jour, pour `day_time` (0 à 24 000) : intégrale exacte
    /// de l'inverse de la vitesse. 0 au lever, `1000 × durée` au coucher, 24 000 au lever suivant.
    pub fn reel_depuis_lever(&self, day_time: i64) -> f64 {
        let p = day_time.rem_euclid(TICS_PAR_JOUR) as f64;
        let phi = angle_depuis_midi(day_time);
        let echelle = TICS_PAR_JOUR as f64 / (2.0 * PI);
        p + self.k() * echelle * (phi.sin() + 1.0)
    }

    /// Heure d'horloge (0 à 24) à `day_time`.
    pub fn heure_horloge(&self, day_time: i64) -> f32 {
        ((self.lever() as f64 + self.reel_depuis_lever(day_time) / 1000.0).rem_euclid(24.0)) as f32
    }

    /// Hauteur du soleil, en degrés, à l'heure d'horloge `heure`.
    pub fn hauteur_soleil(&self, heure: f32) -> f32 {
        let d = self.direction(angle_horaire(heure), self.declinaison);
        (d[1] as f64).asin().to_degrees() as f32
    }

    /// Direction d'un astre de déclinaison `declinaison` (degrés) à l'angle horaire `angle`
    /// (radians, 0 au méridien, positif vers l'ouest), dans le repère du monde : x à l'est, y en
    /// haut, z au sud. Vecteur unitaire.
    pub fn direction(&self, angle: f64, declinaison: f32) -> [f32; 3] {
        let (phi, delta) = (rad(self.latitude), rad(declinaison));
        let est = -delta.cos() * angle.sin();
        let nord = phi.cos() * delta.sin() - phi.sin() * delta.cos() * angle.cos();
        let haut = phi.sin() * delta.sin() + phi.cos() * delta.cos() * angle.cos();
        [est as f32, haut as f32, -nord as f32]
    }

    /// Direction du soleil à l'heure d'horloge `heure`.
    pub fn soleil(&self, heure: f32) -> [f32; 3] {
        self.direction(angle_horaire(heure), self.declinaison)
    }

    /// Direction de la lune à l'heure `heure`, `jours` jours (fraction comprise) après une pleine
    /// lune du jeu : elle prend du retard sur le soleil (élongation) et suit l'écliptique, haute
    /// les nuits de pleine lune d'hiver.
    pub fn lune(&self, heure: f32, jours: f64) -> [f32; 3] {
        let e = elongation_lune(jours);
        let decl = if self.latitude == 0.0 {
            0.0
        } else {
            declinaison_ecliptique(self.position as f64, e)
        };
        self.direction(angle_horaire(heure) - e, decl)
    }

    /// Direction d'une étoile d'ascension droite `ad` (radians) et de déclinaison `decl` (degrés) :
    /// le ciel tourne autour du pôle, et glisse d'un tour par an.
    pub fn etoile(&self, heure: f32, ad: f64, decl: f32) -> [f32; 3] {
        let ad_soleil = 2.0 * PI * (self.position as f64 - 0.125);
        self.direction(angle_horaire(heure) + ad_soleil - ad, decl)
    }

    /// Le repère du ciel étoilé à l'heure `heure` : tourne d'un coup toutes les étoiles d'une image
    /// (`RepereEtoiles::direction` rend ce que rend `etoile`).
    pub fn repere_etoiles(&self, heure: f32) -> RepereEtoiles {
        let theta = angle_horaire(heure) + 2.0 * PI * (self.position as f64 - 0.125);
        let phi = rad(self.latitude);
        RepereEtoiles { cos_t: theta.cos(), sin_t: theta.sin(), cos_phi: phi.cos(), sin_phi: phi.sin() }
    }

    /// Direction du pôle céleste (l'axe autour duquel le ciel tourne).
    pub fn pole(&self) -> [f32; 3] {
        let phi = rad(self.latitude);
        [0.0, phi.sin() as f32, -phi.cos() as f32]
    }

    /// Heure d'horloge à l'heure solaire `heure` (6 h au lever, 18 h au coucher).
    pub fn heure_horloge_solaire(&self, heure: f32) -> f32 {
        self.heure_horloge(ambiance::heure_vers_ticks(heure))
    }

    /// Durée de la nuit, en heures.
    pub fn duree_nuit(&self) -> f32 {
        24.0 - self.duree()
    }
}

/// Le ciel étoilé tourné à une heure donnée (`CielDuJour::repere_etoiles`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepereEtoiles {
    cos_t: f64,
    sin_t: f64,
    cos_phi: f64,
    sin_phi: f64,
}

impl RepereEtoiles {
    /// Direction [est, haut, sud] d'une étoile donnée par `equatoriale`.
    pub fn direction(&self, e: [f64; 3]) -> [f32; 3] {
        let x = self.cos_t * e[0] + self.sin_t * e[1];
        let y = self.sin_t * e[0] - self.cos_t * e[1];
        let nord = self.cos_phi * e[2] - self.sin_phi * x;
        let haut = self.sin_phi * e[2] + self.cos_phi * x;
        [-y as f32, haut as f32, -nord as f32]
    }
}

/// Une étoile d'ascension droite `ad` (radians) et de déclinaison `decl` (degrés), en coordonnées
/// fixes du ciel, calculées une fois pour toutes.
pub fn equatoriale(ad: f64, decl: f32) -> [f64; 3] {
    let d = rad(decl);
    [d.cos() * ad.cos(), d.cos() * ad.sin(), d.sin()]
}

/// Force du soleil à l'heure solaire `heure` : le sinus de sa hauteur réelle, de 0 (sous l'horizon)
/// à 1 (zénith). La seule force du soleil (D2) : ressenti, chaleur des blocs, neige. Le soleil
/// d'hiver, à 21° à midi, chauffe donc 0,36 ; celui d'été, à 67°, 0,92 ; le jour du jeu, 1 à midi.
pub fn force_soleil(ciel: &CielDuJour, heure: f32) -> f32 {
    let h = ciel.hauteur_soleil(ciel.heure_horloge_solaire(heure));
    if h.is_finite() { (h.to_radians().sin()).max(0.0) } else { 0.0 }
}

/// Poids d'une heure solaire en temps réel : tics réels par tic du jeu à cette heure (l'inverse de
/// la vitesse de l'horloge). 1 pour le jour du jeu ; l'hiver, plus la nuit, moins le jour.
pub fn poids_reel(ciel: &CielDuJour, heure: f32) -> f32 {
    let v = ciel.vitesse(ambiance::heure_vers_ticks(heure));
    if v.is_finite() && v > 0.0 { 1.0 / v } else { 1.0 }
}

/// Moyenne de `f(heure solaire)` sur la journée, pondérée par le temps réel (`poids_reel`), moins
/// sa moyenne à poids égaux (celle du jour du jeu). Ce qu'une moyenne journalière gagne ou perd
/// parce que les heures de la nuit durent plus (ou moins) longtemps. 0 pour le jour du jeu.
pub fn ecart_moyen_reel(ciel: &CielDuJour, f: impl Fn(f32) -> f32) -> f32 {
    const N: usize = 48;
    let (mut somme_p, mut somme_pf, mut somme_f) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..N {
        let h = (i as f32 + 0.5) * 24.0 / N as f32;
        let (p, v) = (poids_reel(ciel, h), f(h));
        somme_p += p;
        somme_pf += p * v;
        somme_f += v;
    }
    if somme_p > 0.0 { somme_pf / somme_p - somme_f / N as f32 } else { 0.0 }
}

/// Déclinaison (degrés) qui donne une durée du jour `duree` (heures) à la latitude `latitude`.
fn declinaison_pour_duree(latitude: f32, hauteur_lever: f32, duree: f32) -> f32 {
    let (phi, h0) = (rad(latitude), rad(hauteur_lever));
    let angle = rad(duree.clamp(DUREE_MIN, DUREE_MAX) * 15.0 / 2.0);
    let a = angle.cos() * phi.cos();
    let r = a.hypot(phi.sin());
    let alpha = a.atan2(phi.sin());
    let d = ((h0.sin() / r).clamp(-1.0, 1.0).asin() - alpha).to_degrees() as f32;
    d.clamp(-OBLIQUITE, OBLIQUITE)
}

/// Déclinaison du soleil (degrés) à la position `position` de l'année : +23,44° au cœur de l'été,
/// -23,44° au cœur de l'hiver, 0 au cœur du printemps et de l'automne.
pub fn declinaison(position: f32) -> f32 {
    OBLIQUITE * (2.0 * std::f32::consts::PI * (position - 0.125)).sin()
}

/// Déclinaison du point de l'écliptique situé `ecart` radians après le soleil.
fn declinaison_ecliptique(position: f64, ecart: f64) -> f32 {
    (OBLIQUITE as f64 * (2.0 * PI * (position - 0.125) + ecart).sin()) as f32
}

/// Élongation de la lune (radians, 0 nouvelle lune, π pleine lune) `jours` après une pleine lune du
/// jeu : les huit phases du jeu, une par jour, en huit jours.
pub fn elongation_lune(jours: f64) -> f64 {
    (PI + jours * PI / 4.0).rem_euclid(2.0 * PI)
}

/// Jours écoulés depuis la dernière pleine lune (fraction comprise), pour `day_time` : la lune du
/// jeu est pleine tout le jour 0 de son cycle de 8 jours (timeline `moon`) ; le mod la met pleine au
/// milieu de cette nuit-là (minuit, `day_time` 18 000), d'où le décalage de 0,75 jour (F6).
pub fn jours_de_lune(day_time: i64) -> f64 {
    (day_time.rem_euclid(8 * TICS_PAR_JOUR) as f64 / TICS_PAR_JOUR as f64 - 0.75).rem_euclid(8.0)
}

/// Angle horaire du soleil (radians) à l'heure d'horloge `heure`.
pub fn angle_horaire(heure: f32) -> f64 {
    (heure as f64 - 12.0) * PI / 12.0
}

/// Éclat des étoiles (0 à 1) selon la hauteur du soleil : nul au-dessus de -2°, plein sous -12°.
pub fn eclat_etoiles(hauteur_soleil: f32) -> f32 {
    ((-2.0 - hauteur_soleil) / 10.0).clamp(0.0, 1.0)
}

/// Tics du calendrier en temps réel pour `day_time` : les jours entiers, plus le temps réel écoulé
/// depuis le lever. Croît avec `day_time` ; égal à `day_time` à chaque lever et pour le jour du jeu.
/// `ciel` est le ciel du jour de `day_time`.
pub fn tics_reels(day_time: i64, ciel: &CielDuJour) -> i64 {
    let jours = jour_de(day_time);
    jours.saturating_mul(TICS_PAR_JOUR).saturating_add(ciel.reel_depuis_lever(day_time).round() as i64)
}

/// Angle du jour du jeu compté depuis midi (radians) : 0 à midi, ±π/2 au lever et au coucher.
fn angle_depuis_midi(day_time: i64) -> f64 {
    let p = day_time.rem_euclid(TICS_PAR_JOUR) as f64;
    2.0 * PI * (p - 6_000.0) / TICS_PAR_JOUR as f64
}

fn rad(degres: f32) -> f64 {
    (degres as f64).to_radians()
}

/// Heure en « 7 h 05 » (minutes arrondies), pour le joueur.
pub fn heure_lisible(heure: f32) -> (u32, u32) {
    let minutes = ((heure.rem_euclid(24.0) * 60.0).round() as u32) % (24 * 60);
    (minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VRAI: ReglageJour = ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };

    /// Le ciel du cœur de la saison `i` (0 printemps, 1 été, 2 automne, 3 hiver), 28 jours par saison.
    fn coeur(i: i64) -> CielDuJour {
        CielDuJour::du_jour(i * 28 + 14, &VRAI)
    }

    #[test]
    fn solstices_et_equinoxes_a_46_degres() {
        let ete = coeur(1);
        let hiver = coeur(3);
        let printemps = coeur(0);
        // Solstice d'été : environ 15 h 50 de jour, lever vers 4 h 05.
        assert!((ete.duree() - 15.85).abs() < 0.2, "{}", ete.duree());
        assert!((ete.lever() - 4.1).abs() < 0.15, "{}", ete.lever());
        // Solstice d'hiver : environ 8 h 40, lever vers 7 h 40.
        assert!((hiver.duree() - 8.65).abs() < 0.2, "{}", hiver.duree());
        assert!((hiver.coucher() - 16.3).abs() < 0.15, "{}", hiver.coucher());
        // Cœur du printemps (date au milieu du jour, à peine après l'équinoxe) : un peu plus de 12 h
        // (réfraction).
        assert!((printemps.duree() - 12.2).abs() < 0.1, "{}", printemps.duree());
        // Hauteur à midi : 21° l'hiver, 67° l'été.
        assert!((hiver.hauteur_a_midi() - 20.6).abs() < 0.5);
        assert!((ete.hauteur_a_midi() - 67.4).abs() < 0.5);
        assert!((ete.hauteur_soleil(12.0) - ete.hauteur_a_midi()).abs() < 0.01);
    }

    #[test]
    fn la_duree_glisse_jour_apres_jour_sans_saut() {
        let mut avant = CielDuJour::du_jour(0, &VRAI).duree();
        for jour in 1..(28 * 4 * 2) {
            let d = CielDuJour::du_jour(jour, &VRAI).duree();
            // Au plus 15 minutes d'un jour à l'autre avec des saisons de 28 jours (année de 112 jours).
            assert!((d - avant).abs() < 0.25, "jour {jour} : {avant} → {d}");
            avant = d;
        }
    }

    #[test]
    fn le_jour_du_jeu_garde_ses_douze_heures() {
        let c = CielDuJour::du_jeu();
        assert!((c.duree() - 12.0).abs() < 1e-4);
        for t in [0, 3000, 6000, 12_000, 18_000, 23_999] {
            assert!((c.vitesse(t) - 1.0).abs() < 1e-6);
            assert!((c.reel_depuis_lever(t) - t as f64).abs() < 1e-6);
            assert_eq!(tics_reels(t + 48_000, &c), t + 48_000);
        }
        // Coupé, le jour des saisons rend le jour du jeu.
        assert_eq!(CielDuJour::du_jour(40, &ReglageJour::DU_JEU), CielDuJour::du_jeu());
        assert_eq!(CielDuJour::du_jour(40, &ReglageJour { actif: false, ..VRAI }), CielDuJour::du_jeu());
        // Soleil au zénith à midi, plein est à 6 h.
        let s = c.soleil(12.0);
        assert!((s[1] - 1.0).abs() < 1e-5);
        let s = c.soleil(6.0);
        assert!((s[0] - 1.0).abs() < 1e-5 && s[1].abs() < 1e-5);
    }

    #[test]
    fn l_horloge_fait_la_vraie_duree_le_jour_et_la_nuit() {
        for c in [coeur(1), coeur(3), coeur(0)] {
            let d = c.duree() as f64;
            // Le jour du jeu (0 à 12 000) dure la vraie durée du jour, la journée 24 000 tics.
            assert!((c.reel_depuis_lever(12_000) - 1000.0 * d).abs() < 1e-6);
            assert!((c.reel_depuis_lever(23_999) - 24_000.0).abs() < 2.0);
            // Somme des pas : l'inverse de la vitesse s'intègre bien en `reel_depuis_lever`.
            let somme: f64 = (0..12_000).map(|t| 1.0 / c.vitesse(t) as f64).sum();
            assert!((somme - 1000.0 * d).abs() < 2.0, "{somme} contre {}", 1000.0 * d);
            // Vitesse lisse : 1 au lever et au coucher.
            assert!((c.vitesse(0) - 1.0).abs() < 1e-5 && (c.vitesse(12_000) - 1.0).abs() < 1e-5);
            // Heure d'horloge : lever, midi, coucher.
            assert!((c.heure_horloge(0) - c.lever()).abs() < 1e-3);
            assert!((c.heure_horloge(6_000) - 12.0).abs() < 1e-3);
            assert!((c.heure_horloge(12_000) - c.coucher()).abs() < 1e-3);
        }
        // L'été, le jour s'étire (l'horloge ralentit à midi), la nuit file.
        let ete = coeur(1);
        assert!(ete.vitesse(6_000) < 0.7 && ete.vitesse(18_000) > 1.9);
    }

    #[test]
    fn les_tics_reels_croissent_et_valent_le_jour_a_chaque_lever() {
        let c = coeur(3);
        let mut avant = tics_reels(240_000, &c);
        assert_eq!(avant, 240_000);
        for t in (240_001..264_000).step_by(37) {
            let r = tics_reels(t, &c);
            assert!(r >= avant);
            avant = r;
        }
        assert_eq!(tics_reels(264_000, &c), 264_000);
        // La nuit d'hiver, du coucher au lever suivant, compte ses 15 h et quelques en temps réel.
        let nuit = tics_reels(264_000, &c) - tics_reels(252_000, &c);
        assert!((nuit as f32 - 1000.0 * (24.0 - c.duree())).abs() < 2.0);
    }

    #[test]
    fn le_soleil_se_leve_au_sud_est_l_hiver_et_passe_au_sud() {
        let hiver = coeur(3);
        let s = hiver.soleil(hiver.lever());
        assert!(s[1].abs() < 0.03, "au ras de l'horizon : {s:?}");
        assert!(s[0] > 0.0 && s[2] > 0.0, "sud-est : {s:?}");
        let midi = hiver.soleil(12.0);
        assert!(midi[0].abs() < 1e-5 && midi[2] > 0.0, "au sud : {midi:?}");
        // L'été, il se lève au nord-est.
        let ete = coeur(1);
        let s = ete.soleil(ete.lever());
        assert!(s[0] > 0.0 && s[2] < 0.0, "nord-est : {s:?}");
    }

    #[test]
    fn la_lune_pleine_est_au_sud_a_minuit_et_haute_l_hiver() {
        let hiver = coeur(3);
        let ete = coeur(1);
        let l = hiver.lune(0.0, 0.0);
        assert!(l[0].abs() < 1e-4 && l[2] > 0.0);
        // Pleine lune d'hiver plus haute que celle d'été.
        assert!(l[1] > ete.lune(0.0, 0.0)[1] + 0.5);
        // Nouvelle lune : près du soleil.
        let n = hiver.lune(12.0, 4.0);
        let s = hiver.soleil(12.0);
        let produit: f32 = (0..3).map(|i| n[i] * s[i]).sum();
        assert!(produit > 0.99);
        assert!((elongation_lune(0.0) - PI).abs() < 1e-9 && elongation_lune(4.0).abs() < 1e-9);
        assert!((jours_de_lune(24_000 * 9 + 12_000) - 0.75).abs() < 1e-9);
    }

    #[test]
    fn la_lune_du_jour_zero_est_pleine_a_minuit_au_sud() {
        // Partant de `day_time` (F6) : la lune du jeu est pleine le jour 0 de son cycle ; le mod la
        // dessine pleine, à l'opposé du soleil, au milieu de cette nuit.
        for c in [CielDuJour::du_jeu(), coeur(3)] {
            for cycle in [0, 8, 16] {
                let t = cycle * TICS_PAR_JOUR + 18_000;
                let jours = jours_de_lune(t);
                assert!(jours.abs() < 1e-9, "{jours}");
                let heure = c.heure_horloge(t);
                let l = c.lune(heure, jours);
                let s = c.soleil(heure);
                let produit: f32 = (0..3).map(|i| l[i] * s[i]).sum();
                assert!(produit < -0.99, "à l'opposé du soleil : {produit}");
                assert!(l[1] > 0.0 && l[2] >= -1e-3, "haute, au sud : {l:?}");
            }
        }
        // Quatre jours plus tard, nouvelle lune : près du soleil à midi.
        let c = coeur(1);
        let t = 4 * TICS_PAR_JOUR + 6_000;
        let (l, s) = (c.lune(c.heure_horloge(t), jours_de_lune(t)), c.soleil(c.heure_horloge(t)));
        assert!((0..3).map(|i| l[i] * s[i]).sum::<f32>() > 0.9);
    }

    #[test]
    fn l_amplitude_multiplie_l_ecart_a_douze_heures() {
        let reglage = |a: f32| ReglageJour { amplitude: a, ..VRAI };
        for jour in [42, 98, 14, 70] {
            let vrai = CielDuJour::du_jour(jour, &VRAI).duree();
            for a in [0.0, 0.25, 0.5, 0.75] {
                let d = CielDuJour::du_jour(jour, &reglage(a)).duree();
                let voulu = 12.0 + a * (vrai - 12.0);
                assert!((d - voulu).abs() < 0.01, "jour {jour}, {a} : {d} contre {voulu}");
            }
        }
        // Une valeur invalide garde le vrai jour.
        assert_eq!(CielDuJour::du_jour(98, &reglage(f32::NAN)), CielDuJour::du_jour(98, &VRAI));
        // À 0, le soleil se lève à 6 h et se couche à 18 h.
        let plat = CielDuJour::du_jour(98, &reglage(0.0));
        assert!((plat.lever() - 6.0).abs() < 0.01, "{}", plat.lever());
        assert!((plat.hauteur_soleil(plat.lever()) - HAUTEUR_LEVER).abs() < 0.05);
    }

    #[test]
    fn la_date_du_ciel_est_le_milieu_du_jour_et_le_calendrier_ne_saute_pas() {
        // Une saison d'un jour (année de 4 jours) : chaque jour a sa saison, et le calendrier reste
        // continu d'un jour à l'autre (D4).
        let r = ReglageJour { jours_par_saison: 1, ..VRAI };
        let ciels: Vec<CielDuJour> = (0..8).map(|j| CielDuJour::du_jour(j, &r)).collect();
        assert!((ciels[1].declinaison - OBLIQUITE).abs() < 0.01, "jour 1 : été");
        assert!((ciels[3].declinaison + OBLIQUITE).abs() < 0.01, "jour 3 : hiver");
        assert!(ciels[0].declinaison.abs() < 0.01 && ciels[2].declinaison.abs() < 0.01);
        for j in 0..7i64 {
            let fin = tics_reels((j + 1) * TICS_PAR_JOUR - 1, &ciels[j as usize]);
            let debut = tics_reels((j + 1) * TICS_PAR_JOUR, &ciels[j as usize + 1]);
            assert!((debut - fin) <= 3 && debut >= fin, "jour {j} : {fin} → {debut}");
            // Au lever, l'horloge avance à 1 : changer de ciel n'y fait pas sauter la vitesse.
            assert!((ciels[j as usize].vitesse(0) - 1.0).abs() < 1e-5);
        }
        assert_eq!(jour_de(-1), -1);
        assert_eq!(jour_de(23_999), 0);
        assert_eq!(jour_de(24_000), 1);
    }

    #[test]
    fn la_nuit_le_ciel_dessine_glisse_vers_le_lendemain() {
        let r = ReglageJour { jours_par_saison: 1, ..VRAI };
        let (auj, demain) = (CielDuJour::du_jour(0, &r), CielDuJour::du_jour(1, &r));
        // Le jour, le ciel du jour.
        assert_eq!(auj.dessine(&demain, 6_000).0, auj);
        // Au lever suivant, celui du lendemain, à son heure de lever.
        let (c, h) = auj.dessine(&demain, 23_999);
        assert!((c.declinaison - demain.declinaison).abs() < 0.01);
        assert!((h - demain.lever()).abs() < 0.01, "{h} contre {}", demain.lever());
        // Sans saut : d'un tic à l'autre, la déclinaison bouge peu.
        let mut avant = auj.dessine(&demain, 12_000).0.declinaison;
        for t in (12_001..24_000).step_by(50) {
            let d = auj.dessine(&demain, t).0.declinaison;
            assert!((d - avant).abs() < 0.2, "{t} : {avant} → {d}");
            avant = d;
        }
    }

    #[test]
    fn le_repere_des_etoiles_tourne_comme_chaque_etoile() {
        for c in [coeur(3), coeur(1), CielDuJour::du_jeu()] {
            for heure in [0.0f32, 5.5, 13.0, 21.7] {
                let r = c.repere_etoiles(heure);
                for (ad, decl) in [(0.3f64, 12.0f32), (4.0, -40.0), (2.2, 80.0)] {
                    let a = c.etoile(heure, ad, decl);
                    let b = r.direction(equatoriale(ad, decl));
                    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-5), "{a:?} contre {b:?}");
                }
            }
        }
    }

    #[test]
    fn la_force_du_soleil_suit_sa_hauteur_reelle() {
        let (hiver, ete) = (coeur(3), coeur(1));
        // Midi solaire : 21° l'hiver, 67° l'été.
        assert!((force_soleil(&hiver, 12.0) - 20.6f32.to_radians().sin()).abs() < 0.01);
        assert!((force_soleil(&ete, 12.0) - 67.4f32.to_radians().sin()).abs() < 0.01);
        // La nuit, rien ; au lever, presque rien.
        assert_eq!(force_soleil(&hiver, 0.0), 0.0);
        assert!(force_soleil(&hiver, 6.0) < 0.02);
        // Le jour du jeu : l'ancienne courbe, 1 à midi, sinus de l'heure.
        let jeu = CielDuJour::du_jeu();
        for h in [6.0f32, 8.0, 12.0, 15.0, 17.5] {
            let ancienne = ((h - 6.0) / 12.0 * std::f32::consts::PI).sin();
            assert!((force_soleil(&jeu, h) - ancienne).abs() < 0.01, "{h}");
        }
    }

    #[test]
    fn les_heures_de_la_nuit_d_hiver_pesent_plus_en_temps_reel() {
        let (hiver, ete, jeu) = (coeur(3), coeur(1), CielDuJour::du_jeu());
        // Poids : l'inverse de la vitesse.
        assert!(poids_reel(&hiver, 0.0) > 1.2 && poids_reel(&hiver, 12.0) < 0.8);
        assert!((poids_reel(&jeu, 3.0) - 1.0).abs() < 1e-6);
        // La part de nuit pèse la durée réelle de la nuit.
        let nuit = |h: f32| if (6.0..18.0).contains(&h) { 0.0 } else { 1.0 };
        assert!((ecart_moyen_reel(&hiver, nuit) - (hiver.duree_nuit() / 24.0 - 0.5)).abs() < 0.01);
        assert!((ecart_moyen_reel(&ete, nuit) - (ete.duree_nuit() / 24.0 - 0.5)).abs() < 0.01);
        assert!(ecart_moyen_reel(&jeu, nuit).abs() < 1e-5);
    }

    #[test]
    fn les_etoiles_tournent_autour_du_pole() {
        let c = coeur(2);
        let p = c.pole();
        // L'étoile polaire reste au pôle à toute heure.
        for h in [0.0, 6.0, 21.0] {
            let e = c.etoile(h, 1.0, 90.0);
            assert!((0..3).all(|i| (e[i] - p[i]).abs() < 1e-4), "{e:?}");
        }
        // Le pôle est à 46° de hauteur, au nord.
        assert!((p[1] - LATITUDE.to_radians().sin()).abs() < 1e-5 && p[2] < 0.0);
        assert_eq!(eclat_etoiles(5.0), 0.0);
        assert_eq!(eclat_etoiles(-20.0), 1.0);
    }

    #[test]
    fn l_heure_se_lit_en_heures_et_minutes() {
        assert_eq!(heure_lisible(7.6667), (7, 40));
        assert_eq!(heure_lisible(23.999), (0, 0));
        assert_eq!(heure_lisible(-1.0), (23, 0));
    }
}
