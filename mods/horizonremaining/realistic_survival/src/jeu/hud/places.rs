//! Ce que le HUD décide sans dessiner : places, décalages, choix calme / panneau / danger, seuils,
//! gouttes et tiges. Fonctions pures, essayées par les tests ; les règles de jeu restent dans
//! `domaine` (seuils du corps, de la soif, de la nutrition), on ne fait que les lire.

use std::sync::LazyLock;

use crate::domaine::climat;
use crate::domaine::corps::{self, EtatCorps};
use crate::domaine::hydratation;
use crate::domaine::maladie::{SEUIL_MANQUE, Stade};
use crate::domaine::meteo::Ciel;
use crate::domaine::nutrition;
use crate::domaine::reglages::Reglages;
use crate::domaine::saisons::Famille;
use crate::jeu::etat::EtatJoueur;

use super::glyphes::{self, Glyphe};

/// Barre d'objets du jeu : 182 × 22 au centre, en bas.
pub const BARRE_L: f32 = 182.0;
pub const BARRE_H: f32 = 22.0;
/// Case de la main secondaire, à côté de la barre (vanilla : 29 px avec son écart).
pub const DECALAGE_MAIN_SECONDAIRE: f32 = 29.0;
/// Indicateur d'attaque « barre d'objets » (18 px à 6 px de la barre).
pub const DECALAGE_INDICATEUR: f32 = 20.0;
/// Sous ce pourcentage, la tige de nutrition se creuse et, pour un groupe dont le manque a un effet,
/// un « ! » s'ajoute (maquette validée) : il prévient avant les effets du mod, qui commencent sous
/// 20 % (`nutrition::SEUIL_CARENCE`).
pub const SEUIL_NUTRI: f32 = 30.0;
/// Bornes de la jauge du corps, en °C.
pub const JAUGE_MIN: f32 = 33.0;
pub const JAUGE_MAX: f32 = 41.0;

/// Les repères de l'écran : sa taille et la barre d'objets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ecran {
    pub gw: f32,
    pub gh: f32,
    pub hb_x: f32,
    pub hb_y: f32,
}

impl Ecran {
    pub fn new(gw: f32, gh: f32) -> Ecran {
        Ecran {
            gw,
            gh,
            hb_x: (gw / 2.0).floor() - 91.0,
            hb_y: gh - BARRE_H,
        }
    }
}

/// Ce qui occupe les côtés de la barre d'objets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cotes {
    pub main_gauche: bool,
    pub main_secondaire: bool,
    pub indicateur_barre: bool,
}

/// Décalages (température vers la gauche, nutrition vers la droite). Comme le jeu : la case de la
/// main secondaire est du côté opposé à la main principale, l'indicateur d'attaque du même côté que
/// la main principale... de l'autre côté de la case (`Gui.renderItemHotbar`).
pub fn decalages(c: Cotes) -> (f32, f32) {
    let main_sec = if c.main_secondaire { DECALAGE_MAIN_SECONDAIRE } else { 0.0 };
    let indic = if c.indicateur_barre { DECALAGE_INDICATEUR } else { 0.0 };
    if c.main_gauche {
        (indic, main_sec)
    } else {
        (main_sec, indic)
    }
}

/// Le danger que dit le panneau de température : flocon ou flamme et cadre de 2 px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    Froid,
    Chaud,
}

/// Froid dès les frissons, chaud dès l'hyperthermie (« chaud » seul n'a aucun effet en jeu).
pub fn danger(etat: EtatCorps) -> Option<Danger> {
    if etat <= EtatCorps::Frissons {
        Some(Danger::Froid)
    } else if etat >= EtatCorps::Hyperthermie {
        Some(Danger::Chaud)
    } else {
        None
    }
}

/// Le cadre clignote quand le corps perd de la vie ou ralentit : hypothermie et au-delà, coup de
/// chaleur et au-delà (seuils des réglages : 35 °C et 39,5 °C par défaut).
pub fn grave(etat: EtatCorps) -> bool {
    etat <= EtatCorps::Hypothermie || etat >= EtatCorps::CoupDeChaleur
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tendance {
    Baisse,
    Hausse,
}

/// Ce qui pèse sur le ressenti et que le client sait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Abri,
    /// Le vent qui refroidit.
    Vent,
    /// Le vent qui réchauffe, au-delà de 37 °C (`climat::vent_brulant`).
    VentBrulant,
    Mouille,
}

impl Cause {
    pub fn glyphe(self) -> Glyphe {
        match self {
            Cause::Abri => glyphes::ABRI,
            Cause::Vent => glyphes::VENT,
            Cause::VentBrulant => glyphes::VENT_BRULANT,
            Cause::Mouille => glyphes::MOUILLE,
        }
    }
}

/// Mouillure au-delà de laquelle « mouillé » se dit (même seuil que l'ancien HUD).
pub const SEUIL_MOUILLE: f32 = 0.05;
/// Effet du vent (°C, froid ou brûlure) à partir duquel le vent se dit.
pub const SEUIL_VENT: f32 = 1.0;
/// Écart (°C) entre l'intérieur et l'air à partir duquel l'abri compte : un abri qui ne change rien
/// au ressenti n'en est pas une cause.
pub const ECART_ABRI: f32 = 3.0;

/// L'abri change le ressenti : l'intérieur s'écarte d'au moins `ECART_ABRI` de l'air.
pub fn abri_compte(e: &EtatJoueur) -> bool {
    e.abri && e.t_interieur.is_finite() && (e.t_interieur - e.t_amb).abs() >= ECART_ABRI
}

/// Les causes, de gauche à droite : abri, vent, mouillé.
pub fn causes(e: &EtatJoueur) -> Vec<Cause> {
    let mut v = Vec::new();
    if abri_compte(e) {
        v.push(Cause::Abri);
    } else if vent_compte(e) {
        v.push(if vent_brule(e) { Cause::VentBrulant } else { Cause::Vent });
    }
    if e.mouillure > SEUIL_MOUILLE {
        v.push(Cause::Mouille);
    }
    v
}

/// Le vent refroidit le joueur, ou le réchauffe au-delà de 37 °C (à découvert : le serveur envoie
/// un vent nul sous un toit, sous les arbres et hors du monde principal), d'après la règle du
/// ressenti (`climat::effet_du_vent`).
pub fn vent_compte(e: &EtatJoueur) -> bool {
    !e.abri && !e.sous_terre && climat::effet_du_vent(e.t_amb, e.vent).abs() >= SEUIL_VENT
}

/// Le vent que le HUD montre : celui du ressenti (`e.vent`, tempête comprise à découvert depuis la
/// quatrième passe ; le vent du jour seul quand les modules du corps sont coupés ou sous le
/// couvert), ou la tempête que le serveur envoie au joueur s'il est plus fort (en selle, sous un
/// arbre, au retour d'un abri : les deux ne se mettent pas à jour au même moment).
pub fn vent_vu(e: &EtatJoueur) -> f32 {
    crate::jeu::vent::vent_du_hud(e.vent)
}

/// Le vent réchauffe le joueur (au-delà de 37 °C) plutôt qu'il ne le refroidit.
pub fn vent_brule(e: &EtatJoueur) -> bool {
    climat::effet_du_vent(e.t_amb, e.vent) > 0.0
}

/// Le vent se montre au médaillon et sur la carte Saison : quand il change le ressenti, ou quand une
/// tempête souffle à découvert, même par temps doux (revue E1 de la troisième passe). Les causes du
/// ressenti lisent `vent_compte`.
pub fn vent_se_voit(e: &EtatJoueur) -> bool {
    vent_compte(e) || (!e.abri && !e.sous_terre && vent_vu(e) >= crate::domaine::vent::SEUIL_KMH)
}

/// Au calme, la jauge seule ; dès qu'il y a quelque chose à dire, le panneau.
pub fn calme(danger: Option<Danger>, causes: &[Cause], tendance: Option<Tendance>) -> bool {
    danger.is_none() && causes.is_empty() && tendance.is_none()
}

/// Hauteur du panneau de température.
pub fn hauteur_thermique(calme: bool) -> f32 {
    if calme { 10.0 } else { 22.0 }
}

/// Abscisse d'une température sur une jauge de `largeur` px partant de `gx`.
pub fn position_jauge(t: f32, gx: f32, largeur: f32) -> f32 {
    let t = if t.is_finite() { t } else { 37.0 };
    gx + ((t.clamp(JAUGE_MIN, JAUGE_MAX) - JAUGE_MIN) / (JAUGE_MAX - JAUGE_MIN) * largeur).round()
}

/// Remplissage d'une goutte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Pleine,
    Moitie,
    Vide,
}

/// Les dix gouttes, de droite à gauche : une goutte vaut deux points (`hydratation::points`).
pub fn gouttes(niveau: f32) -> [Part; 10] {
    let n = hydratation::points(niveau);
    std::array::from_fn(|i| {
        let reste = n - 2 * i as i32;
        if reste >= 2 {
            Part::Pleine
        } else if reste == 1 {
            Part::Moitie
        } else {
            Part::Vide
        }
    })
}

/// Soif basse : contours parchemin et tremblement (le seuil du manque, `maladie::SEUIL_MANQUE`).
pub fn soif_basse(niveau: f32) -> bool {
    niveau <= SEUIL_MANQUE
}

/// Stade de la maladie montré par le germe (1 à 4), aucun quand elle ne se voit pas.
pub fn stade_germe(stade: Stade) -> Option<u8> {
    match stade {
        Stade::Saine | Stade::Incubation => None,
        Stade::Malaise => Some(1),
        Stade::Gastro => Some(2),
        Stade::Dysenterie => Some(3),
        Stade::Epuisement => Some(4),
    }
}

/// Ce que dit une tige de nutrition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marque {
    /// Au-dessus de 30 %.
    Pleine,
    /// Sous 30 %, sans effet à craindre (végétaux : seulement le cœur doré).
    Creuse,
    /// Sous 30 %, un effet vient sous 20 % : tige creuse et « ! ».
    Alerte,
}

/// Hauteur pleine d'une tige de `haut` px et sa marque, pour le groupe `groupe` (ordre de
/// `nutrition::GROUPES`).
pub fn tige(v: f32, haut: f32, groupe: usize) -> (f32, Marque) {
    let v = if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 };
    let marque = if v >= SEUIL_NUTRI {
        Marque::Pleine
    } else if nutrition::EFFET_DU_MANQUE.get(groupe).copied().unwrap_or(false) {
        Marque::Alerte
    } else {
        Marque::Creuse
    };
    ((haut * v / 100.0).round(), marque)
}

/// Rangées de cœurs de la monture vivante qui remplacent la faim (`Gui.getVisibleVehicleHeartRows` :
/// un cœur pour deux points de vie, trente au plus, dix par rangée) ; 0 sans monture vivante.
pub fn rangs_monture(vie_max: Option<f32>) -> u32 {
    let Some(v) = vie_max.filter(|v| v.is_finite() && *v > 0.0) else {
        return 0;
    };
    let coeurs = (((v + 0.5) as u32) / 2).min(30);
    coeurs.div_ceil(10)
}

/// Ordonnée des gouttes : au-dessus de la faim, ou des bulles sous l'eau ; sur une monture, au-dessus
/// de ses rangées de cœurs.
pub fn y_soif(e: &Ecran, sous_l_eau: bool, rangs_monture: u32) -> f32 {
    let monture = rangs_monture.saturating_sub(1) as f32 * 10.0;
    e.gh - 49.0 - if sous_l_eau { 10.0 } else { 0.0 } - monture
}

/// Le ciel tel qu'on le voit : la nuit claire n'est pas le beau temps, la pluie d'un climat froid
/// tombe en neige.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CielVu {
    Beau,
    NuitClaire,
    Pluie,
    Orage,
    Neige,
    Brouillard,
}

impl CielVu {
    /// La clé de son nom dans les fichiers de langue (revue E12) : celle du ciel du jour, ou la sienne.
    pub fn cle(self) -> &'static str {
        match self {
            CielVu::Beau => crate::jeu::langue::cle_ciel(Ciel::Anticyclone),
            CielVu::NuitClaire => "ciel_nuit_claire",
            CielVu::Pluie => crate::jeu::langue::cle_ciel(Ciel::Depression),
            CielVu::Orage => crate::jeu::langue::cle_ciel(Ciel::Orage),
            CielVu::Neige => "ciel_neige",
            CielVu::Brouillard => crate::jeu::langue::cle_ciel(Ciel::Brouillard),
        }
    }

    pub fn glyphe(self) -> Glyphe {
        match self {
            CielVu::Beau => glyphes::BEAU,
            CielVu::NuitClaire => glyphes::NUIT_CLAIRE,
            CielVu::Pluie | CielVu::Orage => glyphes::PLUIE,
            CielVu::Neige => glyphes::NEIGE,
            CielVu::Brouillard => glyphes::BROUILLARD,
        }
    }
}

/// Le ciel du moment : beau ou nuit claire, pluie (ou orage) ou neige (`froid` : il neigerait ici,
/// `climat::neige_ici`), brouillard.
pub fn ciel_vu(ciel: Ciel, nuit: bool, froid: bool) -> CielVu {
    match ciel {
        Ciel::Anticyclone if nuit => CielVu::NuitClaire,
        Ciel::Anticyclone => CielVu::Beau,
        Ciel::Depression | Ciel::Orage if froid => CielVu::Neige,
        Ciel::Depression => CielVu::Pluie,
        Ciel::Orage => CielVu::Orage,
        Ciel::Brouillard => CielVu::Brouillard,
    }
}

/// Le joueur voit-il le ciel du calendrier ? Ni dans le Nether, ni dans l'End, ni sous terre.
pub fn ciel_visible(famille: Famille, sous_terre: bool) -> bool {
    !sous_terre && !matches!(famille, Famille::Nether | Famille::End)
}

/// La nuit, d'après la règle du domaine (`climat::de_jour`) et l'heure que le joueur voit au ciel
/// (`ambiance::ticks_vers_heure` : l'horloge suit le vrai jour, `jeu::jour`).
pub fn nuit(heure_apparente: f32) -> bool {
    !climat::de_jour(heure_apparente)
}

/// Les pixels de l'anneau du médaillon (17 × 17) et leur quartier (0 printemps, en haut à droite,
/// puis dans le sens des aiguilles). Calculés une fois.
pub fn anneau() -> &'static [(u8, u8, usize)] {
    static ANNEAU: LazyLock<Vec<(u8, u8, usize)>> = LazyLock::new(|| {
        let mut v = Vec::new();
        for j in 0..17u8 {
            for i in 0..17u8 {
                let (dx, dy) = (i as f32 - 8.0, j as f32 - 8.0);
                if (6.2..=8.6).contains(&dx.hypot(dy)) {
                    let angle = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
                    v.push((i, j, (angle / 90.0) as usize % 4));
                }
            }
        }
        v
    });
    &ANNEAU
}

/// Les trois points de l'aiguille du médaillon (décalages depuis le centre).
pub fn aiguille(saison: usize, jour_saison: u32, jours_par_saison: u32) -> [(f32, f32); 3] {
    let jps = jours_par_saison.max(1) as f32;
    let r = ((saison as f32 + (jour_saison as f32 + 0.5) / jps) * 90.0).to_radians();
    [5.5f32, 7.4, 9.0].map(|d| ((d * r.sin()).round(), -(d * r.cos()).round()))
}

/// Les deux encoches de la zone saine : du seuil effectif des frissons (avancé quand les graisses
/// manquent, `corps::seuil_frissons`) au seuil du chaud (réglages).
pub fn zone_saine(r: &Reglages, graisses_basses: bool) -> [f32; 2] {
    [corps::seuil_frissons(r, graisses_basses), r.seuil_chaud]
}

/// Suivi de la température du corps, une mesure par seconde : la flèche dit la pente des cinq
/// dernières secondes, avec une hystérésis pour ne pas clignoter à la limite.
#[derive(Clone, Debug, Default)]
pub struct Suivi {
    mesures: std::collections::VecDeque<f32>,
    montree: Option<Tendance>,
    /// Secondes depuis que la flèche montrée est apparue.
    age: u32,
}

/// Écart sur la fenêtre (°C) à partir duquel une tendance apparaît.
pub const PENTE_MIN: f32 = 0.05;
/// Écart sous lequel une tendance montrée disparaît.
pub const PENTE_FIN: f32 = 0.02;
/// Une flèche reste au moins tant de secondes.
pub const DUREE_MIN: u32 = 3;
/// Un saut de plus de 1 °C d'une seconde à l'autre (réapparition, commande) vide le suivi.
pub const SAUT_MAX: f32 = 1.0;
const FENETRE: usize = 6;

impl Suivi {
    pub const fn new() -> Suivi {
        Suivi { mesures: std::collections::VecDeque::new(), montree: None, age: 0 }
    }

    pub fn mesurer(&mut self, t: f32) {
        if !t.is_finite() {
            return;
        }
        if self.mesures.back().is_some_and(|d| (t - d).abs() > SAUT_MAX) {
            *self = Suivi::new();
        }
        if self.mesures.len() == FENETRE {
            self.mesures.pop_front();
        }
        self.mesures.push_back(t);
        let d = match (self.mesures.front(), self.mesures.back()) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        };
        let sens = |seuil: f32| {
            if d >= seuil {
                Some(Tendance::Hausse)
            } else if d <= -seuil {
                Some(Tendance::Baisse)
            } else {
                None
            }
        };
        self.age = self.age.saturating_add(1);
        match (self.montree, sens(PENTE_MIN)) {
            // Une pente franche dans l'autre sens remplace la flèche.
            (m, Some(n)) if m != Some(n) => {
                self.montree = Some(n);
                self.age = 0;
            }
            (Some(m), _) if sens(PENTE_FIN) != Some(m) && self.age >= DUREE_MIN => {
                self.montree = None;
            }
            _ => {}
        }
    }

    pub fn tendance(&self) -> Option<Tendance> {
        self.montree
    }
}

/// Signes qui ne commencent jamais une ligne : ils restent collés au mot d'avant.
const COLLES: [&str; 5] = [":", "%", "°C", "km/h", "!"];

/// Coupe un texte en lignes de `max` px au plus, d'après la mesure de la police. Un mot plus long
/// qu'une ligne reste seul sur la sienne ; « : », « % », « °C », « km/h » suivent le mot d'avant.
pub fn couper(texte: &str, max: f32, mesure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut mots: Vec<String> = Vec::new();
    for mot in texte.split_whitespace() {
        match mots.last_mut() {
            Some(d) if COLLES.contains(&mot) => {
                d.push(' ');
                d.push_str(mot);
            }
            _ => mots.push(mot.to_string()),
        }
    }
    let mut lignes = Vec::new();
    let mut courante = String::new();
    for mot in &mots {
        let essai = if courante.is_empty() { mot.clone() } else { format!("{courante} {mot}") };
        if courante.is_empty() || mesure(&essai) <= max {
            courante = essai;
        } else {
            lignes.push(std::mem::replace(&mut courante, mot.clone()));
        }
    }
    if !courante.is_empty() {
        lignes.push(courante);
    }
    lignes
}

/// Un rectangle `[x, y, w, h]` contient-il ce point ?
pub fn dans(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// Deux rectangles se touchent-ils (bords communs compris) ?
pub fn se_touchent(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Abscisse d'un élément de largeur `w` ramenée dans l'écran.
pub fn borne_x(x: f32, w: f32, gw: f32) -> f32 {
    x.min(gw - w).max(0.0)
}

/// Largeurs maximales des cartes de détail (maquette, `scene_detail` de `hud.py`).
pub const CARTE_TEMPERATURE_L: f32 = 122.0;
pub const CARTE_SOIF_L: f32 = 140.0;
pub const CARTE_NUTRITION_L: f32 = 112.0;
pub const CARTE_SAISON_L: f32 = 136.0;
/// Écart entre deux cartes empilées.
pub const ECART_CARTES: f32 = 2.0;

/// Range les cartes de détail du bas (`[x, y, w, h]`, dans l'ordre température, soif, nutrition) :
/// chacune ramenée dans l'écran, puis montée au-dessus de celles qu'elle touche.
pub fn ranger_cartes(cartes: &mut [[f32; 4]], gw: f32) {
    for k in 0..cartes.len() {
        let mut c = cartes[k];
        c[0] = borne_x(c[0], c[2], gw);
        // Au plus autant de montées que de cartes déjà posées.
        for _ in 0..k {
            let Some(dessus) = cartes[..k].iter().filter(|p| se_touchent(c, **p)).map(|p| p[1]).reduce(f32::min)
            else {
                break;
            };
            c[1] = dessus - ECART_CARTES - c[3];
        }
        c[1] = c[1].max(0.0);
        cartes[k] = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_barre_d_objets_est_au_centre_en_bas() {
        let e = Ecran::new(640.0, 360.0);
        assert_eq!((e.hb_x, e.hb_y), (229.0, 338.0));
        // Largeur impaire : arrondi comme le jeu (division entière).
        assert_eq!(Ecran::new(641.0, 360.0).hb_x, 229.0);
    }

    #[test]
    fn la_main_secondaire_et_l_indicateur_decalent_le_bon_cote() {
        let rien = Cotes::default();
        assert_eq!(decalages(rien), (0.0, 0.0));
        // Main droite : case de la main secondaire à gauche, indicateur à droite.
        let c = Cotes { main_secondaire: true, indicateur_barre: true, ..rien };
        assert_eq!(decalages(c), (29.0, 20.0));
        // Main gauche : tout s'inverse.
        let c = Cotes { main_gauche: true, main_secondaire: true, ..rien };
        assert_eq!(decalages(c), (0.0, 29.0));
        let c = Cotes { main_gauche: true, indicateur_barre: true, ..rien };
        assert_eq!(decalages(c), (20.0, 0.0));
    }

    #[test]
    fn calme_panneau_ou_danger() {
        assert!(calme(None, &[], None));
        assert!(!calme(None, &[Cause::Vent], None));
        assert!(!calme(None, &[], Some(Tendance::Hausse)));
        assert!(!calme(Some(Danger::Froid), &[], None));
        assert_eq!(hauteur_thermique(true), 10.0);
        assert_eq!(hauteur_thermique(false), 22.0);
    }

    #[test]
    fn le_danger_suit_les_etats_du_corps() {
        assert_eq!(danger(EtatCorps::Normal), None);
        assert_eq!(danger(EtatCorps::Chaud), None);
        assert_eq!(danger(EtatCorps::Frissons), Some(Danger::Froid));
        assert_eq!(danger(EtatCorps::MortFroid), Some(Danger::Froid));
        assert_eq!(danger(EtatCorps::Hyperthermie), Some(Danger::Chaud));
        assert!(!grave(EtatCorps::Frissons));
        assert!(grave(EtatCorps::Hypothermie));
        assert!(!grave(EtatCorps::Hyperthermie));
        assert!(grave(EtatCorps::CoupDeChaleur));
    }

    #[test]
    fn le_danger_suit_les_seuils_des_reglages() {
        use crate::domaine::corps;
        let r = Reglages::default();
        // 35,2 °C : frissons, danger froid, sans clignoter (maquette de la tempête).
        let e = corps::etat(35.2, &r, false);
        assert_eq!((danger(e), grave(e)), (Some(Danger::Froid), false));
        assert!(grave(corps::etat(34.9, &r, false)));
        // 37,6 °C : chaud, rien à signaler (maquette du détail).
        assert_eq!(danger(corps::etat(37.6, &r, false)), None);
    }

    #[test]
    fn dix_gouttes_pleines_a_droite() {
        use Part::*;
        assert_eq!(gouttes(20.0), [Pleine; 10]);
        assert_eq!(gouttes(0.0), [Vide; 10]);
        let g = gouttes(5.0);
        assert_eq!(&g[..4], &[Pleine, Pleine, Moitie, Vide]);
        // 4,2 points se lisent 5 : la rangée ne se vide qu'à 0.
        assert_eq!(gouttes(4.2), g);
        assert_eq!(gouttes(f32::NAN), [Pleine; 10]);
    }

    #[test]
    fn la_soif_basse_part_du_seuil_du_manque() {
        assert!(soif_basse(6.0));
        assert!(!soif_basse(6.5));
    }

    #[test]
    fn la_tige_se_creuse_sous_trente_et_alerte_si_le_manque_a_un_effet() {
        assert_eq!(tige(100.0, 9.0, 0), (9.0, Marque::Pleine));
        assert_eq!(tige(30.0, 9.0, 0), (3.0, Marque::Pleine));
        assert_eq!(tige(29.9, 9.0, 0), (3.0, Marque::Alerte));
        assert_eq!(tige(-5.0, 9.0, 1), (0.0, Marque::Alerte));
        assert_eq!(tige(26.0, 9.0, 3).1, Marque::Alerte);
        // Les végétaux n'ont pas d'effet sous 20 % : tige creuse, sans « ! ».
        assert_eq!(tige(26.0, 9.0, 2).1, Marque::Creuse);
        assert_eq!(tige(5.0, 9.0, 2).1, Marque::Creuse);
    }

    #[test]
    fn le_germe_dit_le_stade_sur_quatre() {
        assert_eq!(stade_germe(Stade::Incubation), None);
        assert_eq!(stade_germe(Stade::Gastro), Some(2));
        assert_eq!(stade_germe(Stade::Epuisement), Some(4));
    }

    #[test]
    fn sous_l_eau_les_gouttes_montent_au_dessus_des_bulles() {
        let e = Ecran::new(640.0, 360.0);
        assert_eq!(y_soif(&e, false, 0), 311.0);
        assert_eq!(y_soif(&e, true, 0), 301.0);
        // Un cheval de 30 points de vie : deux rangées de cœurs, les gouttes montent d'une.
        assert_eq!(rangs_monture(Some(30.0)), 2);
        assert_eq!(y_soif(&e, false, 2), 301.0);
        assert_eq!(rangs_monture(Some(20.0)), 1);
        assert_eq!(y_soif(&e, false, 1), 311.0);
        assert_eq!(rangs_monture(None), 0);
        assert_eq!(rangs_monture(Some(1000.0)), 3);
    }

    #[test]
    fn la_jauge_va_de_33_a_41() {
        assert_eq!(position_jauge(33.0, 10.0, 63.0), 10.0);
        assert_eq!(position_jauge(41.0, 10.0, 63.0), 73.0);
        assert_eq!(position_jauge(50.0, 10.0, 63.0), 73.0);
        assert_eq!(position_jauge(37.0, 0.0, 63.0), 32.0);
    }

    #[test]
    fn l_anneau_a_quatre_quartiers_egaux() {
        let a = anneau();
        let compte: Vec<usize> = (0..4).map(|q| a.iter().filter(|p| p.2 == q).count()).collect();
        assert!(compte.iter().all(|c| *c == compte[0]), "{compte:?}");
        // Le haut du cercle appartient au printemps, la droite à l'été.
        assert!(a.contains(&(8, 0, 0)));
        assert!(a.contains(&(16, 8, 1)));
    }

    #[test]
    fn l_aiguille_tourne_avec_la_saison() {
        // Début du printemps : presque à midi.
        let p = aiguille(0, 0, 28);
        assert_eq!(p[2], (0.0, -9.0));
        // Milieu de l'hiver : vers le haut à gauche.
        let h = aiguille(3, 13, 28);
        assert!(h[2].0 < 0.0 && h[2].1 < 0.0);
    }

    #[test]
    fn la_tendance_dit_la_pente() {
        let mut s = Suivi::default();
        assert_eq!(s.tendance(), None);
        for t in [37.0, 37.0, 37.01, 37.02] {
            s.mesurer(t);
        }
        assert_eq!(s.tendance(), None);
        for t in [36.9, 36.8, 36.7, 36.6, 36.5, 36.4] {
            s.mesurer(t);
        }
        assert_eq!(s.tendance(), Some(Tendance::Baisse));
        s.mesurer(f32::NAN);
        assert_eq!(s.tendance(), Some(Tendance::Baisse));
    }

    #[test]
    fn la_fleche_a_une_hysteresis() {
        let mut s = Suivi::default();
        // Apparaît dès 0,05 °C sur la fenêtre.
        for t in [37.0, 37.0, 37.0, 37.0, 37.0, 37.06] {
            s.mesurer(t);
        }
        assert_eq!(s.tendance(), Some(Tendance::Hausse));
        // Reste au moins trois secondes, même si la pente retombe.
        for _ in 0..2 {
            s.mesurer(37.06);
            assert_eq!(s.tendance(), Some(Tendance::Hausse));
        }
        // Reste tant que la pente garde 0,02 °C : fenêtre 37,0 → 37,06 encore.
        s.mesurer(37.06);
        assert_eq!(s.tendance(), Some(Tendance::Hausse));
        // Sous 0,02 °C, elle disparaît.
        for _ in 0..6 {
            s.mesurer(37.06);
        }
        assert_eq!(s.tendance(), None);
        // 0,03 °C ne la fait pas réapparaître.
        s.mesurer(37.09);
        assert_eq!(s.tendance(), None);
    }

    #[test]
    fn un_saut_vide_le_suivi() {
        let mut s = Suivi::default();
        for t in [36.0, 35.9, 35.8, 35.7, 35.6, 35.5] {
            s.mesurer(t);
        }
        assert_eq!(s.tendance(), Some(Tendance::Baisse));
        // Réapparition : 37 °C d'un coup, pas de fausse flèche vers le haut.
        s.mesurer(37.0);
        assert_eq!(s.tendance(), None);
        s.mesurer(37.0);
        assert_eq!(s.tendance(), None);
    }

    #[test]
    fn le_ciel_dit_ce_qu_il_montre() {
        use super::super::glyphes::*;
        assert_eq!(ciel_vu(Ciel::Anticyclone, false, false).glyphe(), BEAU);
        let nuit_claire = ciel_vu(Ciel::Anticyclone, true, false);
        assert_eq!((nuit_claire.glyphe(), nuit_claire.cle()), (NUIT_CLAIRE, "ciel_nuit_claire"));
        let neige = ciel_vu(Ciel::Orage, false, true);
        assert_eq!((neige.glyphe(), neige.cle()), (NEIGE, "ciel_neige"));
        assert_eq!(ciel_vu(Ciel::Depression, true, false).glyphe(), PLUIE);
        // La nuit suit l'heure vue au ciel (6 h au lever).
        assert!(nuit(3.0) && !nuit(12.0) && nuit(18.0) && !nuit(6.0));
        assert!(ciel_visible(Famille::Temperee, false));
        assert!(!ciel_visible(Famille::Temperee, true));
        assert!(!ciel_visible(Famille::Nether, false) && !ciel_visible(Famille::End, false));
    }

    #[test]
    fn le_texte_se_coupe_a_la_largeur() {
        let mesure = |t: &str| t.chars().count() as f32 * 6.0;
        let l = couper("Effet : vous brûlez plus, la faim vient 30 % plus vite.", 133.0, mesure);
        assert!(l.iter().all(|x| mesure(x) <= 133.0));
        assert_eq!(l.join(" "), "Effet : vous brûlez plus, la faim vient 30 % plus vite.");
        assert_eq!(couper("", 10.0, mesure), Vec::<String>::new());
        assert_eq!(couper("anticonstitutionnellement", 10.0, mesure).len(), 1);
    }

    #[test]
    fn les_signes_restent_colles_au_mot() {
        let mesure = |t: &str| t.chars().count() as f32 * 6.0;
        // Sans la règle, « : », « % », « °C » et « km/h » commenceraient une ligne.
        for (texte, max) in [
            ("Ressenti 24 °C", 66.0),
            ("Glucides 55 %", 66.0),
            ("Vent 42 km/h", 48.0),
            ("Effet : vous", 36.0),
        ] {
            for l in couper(texte, max, mesure) {
                assert!(!COLLES.iter().any(|c| l.starts_with(c)), "{l:?} dans {texte:?}");
            }
        }
        assert_eq!(couper("Vent 42 km/h", 48.0, mesure), vec!["Vent", "42 km/h"]);
    }

    /// Les cartes de détail telles que `hud::dessiner` les ancre, aux largeurs maximales de la
    /// maquette ; hauteur de quatre lignes.
    fn cartes_a(gw: f32) -> Vec<[f32; 4]> {
        let e = Ecran::new(gw, 240.0);
        let bas = e.gh - 64.0;
        let h = 46.0;
        let x_temp = borne_x(e.hb_x - 5.0 - 70.0, 70.0, gw);
        let droite_temp = x_temp + 70.0;
        let x_nutri = borne_x(e.hb_x + BARRE_L + 5.0, 37.0, gw);
        vec![
            [droite_temp - CARTE_TEMPERATURE_L, bas - h, CARTE_TEMPERATURE_L, h],
            [e.hb_x + BARRE_L - CARTE_SOIF_L, bas - h, CARTE_SOIF_L, h],
            [x_nutri, bas - h, CARTE_NUTRITION_L, h],
        ]
    }

    #[test]
    fn les_cartes_tiennent_dans_l_ecran_sans_se_couvrir() {
        for gw in [320.0, 426.0, 480.0, 640.0] {
            let mut c = cartes_a(gw);
            ranger_cartes(&mut c, gw);
            for r in &c {
                assert!(r[0] >= 0.0 && r[0] + r[2] <= gw, "{gw} : {r:?}");
                assert!(r[1] >= 0.0, "{gw} : {r:?}");
            }
            for i in 0..c.len() {
                for j in 0..i {
                    assert!(!se_touchent(c[i], c[j]), "{gw} : {:?} et {:?}", c[i], c[j]);
                }
            }
        }
        // À 640 px, rien ne bouge : la maquette.
        let mut c = cartes_a(640.0);
        let avant = c.clone();
        ranger_cartes(&mut c, 640.0);
        assert_eq!(c, avant);
        // À 320 px, la soif monte au-dessus de la température.
        let mut c = cartes_a(320.0);
        ranger_cartes(&mut c, 320.0);
        assert!(c[1][1] + c[1][3] <= c[0][1]);
    }

    #[test]
    fn l_abri_ne_compte_que_s_il_change_l_air() {
        let mut e = EtatJoueur { t_amb: 10.0, abri: true, t_interieur: 11.0, ..EtatJoueur::default() };
        assert!(!abri_compte(&e));
        e.t_interieur = 14.0;
        assert!(abri_compte(&e));
        e.t_interieur = f32::NAN;
        assert!(!abri_compte(&e));
    }

    #[test]
    fn les_causes_suivent_l_etat() {
        let mut e = EtatJoueur { t_amb: 5.0, vent: 42.0, ..EtatJoueur::default() };
        assert_eq!(causes(&e), vec![Cause::Vent]);
        e.mouillure = 0.4;
        assert_eq!(causes(&e), vec![Cause::Vent, Cause::Mouille]);
        e.abri = true;
        e.t_interieur = 15.0;
        assert_eq!(causes(&e), vec![Cause::Abri, Cause::Mouille]);
        // Un abri qui ne réchauffe pas : ni abri ni vent (on est à couvert).
        e.t_interieur = 6.0;
        assert_eq!(causes(&e), vec![Cause::Mouille]);
        // Il fait doux : le vent ne refroidit pas.
        let e = EtatJoueur { t_amb: 20.0, vent: 42.0, ..EtatJoueur::default() };
        assert!(causes(&e).is_empty());
        // Au-delà de 37 °C, il réchauffe : le glyphe est en braise.
        let e = EtatJoueur { t_amb: 45.0, vent: 182.0, ..EtatJoueur::default() };
        assert_eq!(causes(&e), vec![Cause::VentBrulant]);
        assert_eq!(Cause::VentBrulant.glyphe(), glyphes::VENT_BRULANT);
        // À 38 °C dans une tempête de 145 km/h, +0,5 °C : sous le seuil, il ne se dit pas.
        let e = EtatJoueur { t_amb: 38.0, vent: 145.0, ..EtatJoueur::default() };
        assert!(causes(&e).is_empty());
        // Le vent du jour ne brûle pas.
        let e = EtatJoueur { t_amb: 45.0, vent: 60.0, ..EtatJoueur::default() };
        assert!(causes(&e).is_empty());
    }
}
