//! Le vent qui pousse (lot « vent ») : où il souffle assez fort pour déporter le joueur, d'où il
//! vient, ses rafales, et la poussée qu'il donne. Règles pures, sans le jeu (ADR 0001) ;
//! l'adaptateur est `jeu::vent`.
//!
//! Choix de Claude du 16/12/2026, revus par Kolann le même jour : le vent ne pousse **qu'en
//! tempête de vent**, à partir de 90 km/h, en proportion du vent ; les tempêtes soufflent jusqu'à
//! 200 km/h. Dans aucun biome il ne pousse toujours.
//! - tout le vent de la tempête : les biomes exposés (les quatre « windswept », les sommets, les
//!   pentes enneigées, les côtes rocheuses, les plaines enneigées, les pics de glace, le désert, les
//!   badlands, les océans et les plages) ;
//! - la moitié dans les autres biomes de surface, tout en altitude : prairie, bosquet, cerisaie à
//!   partir de Y 100 à 130, tout biome à partir de Y 140 à 170, et 30 % de plus au sommet ;
//! - jamais : jungle, forêts denses, marais, mangrove, savane, Nether, End et grottes.

use crate::domaine::meteo::{Ciel, Hasard, MeteoJour};
use crate::domaine::reglages::Reglages;
use crate::domaine::saisons::Saison;

/// Ce que le serveur dit au client du vent chez le joueur, chaque seconde (`etat::VENT`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VentJoueur {
    /// Force de la poussée, difficulté et réglage compris (`force`) ; 0 : rien ne pousse.
    pub force: f32,
    /// Le vent du lieu, en km/h, celui de la tempête ou du jour : pour `/survie meteo`.
    pub kmh: f32,
    /// D'où vient le vent, en degrés : 0 nord, 90 est, 180 sud, 270 ouest (`cap`).
    pub cap: f32,
    /// Le joueur n'a pas le ciel au-dessus de lui (lu par le serveur, pour `/survie meteo`).
    pub abri: bool,
    /// Graine des rafales (`rafale`), la même pour tous les joueurs d'un monde.
    pub graine: u32,
    /// Le joueur est à cheval ou en bateau (lu par le serveur : le client ne le sait pas, essai en
    /// jeu du 17/12) ; la force est alors nulle.
    pub en_selle: bool,
    /// Le filet de poussière qui annonce la tempête, de 0 à 1 (`filet`) ; 0 : aucun filet.
    pub filet: f32,
}

/// Ce que le client lit de son joueur pour savoir si le vent le pousse ; `None` : le jeu ne le dit
/// pas au client.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corps {
    pub spectateur: Option<bool>,
    pub creatif: Option<bool>,
    pub vol: bool,
    pub monde_principal: bool,
    pub passager: Option<bool>,
    pub eau: Option<bool>,
    pub lave: Option<bool>,
    pub echelle: Option<bool>,
    pub elytres: Option<bool>,
    pub lit: Option<bool>,
    pub sante: Option<f32>,
}

/// Le vent ne pousse qu'un joueur en vie, à pied, en survie ou en aventure : ni créatif (vol ou
/// construction), ni spectateur, ni monture, ni nage, ni lave, ni échelle, ni élytres, ni lit. Un
/// état inconnu compte comme « pas poussé », sauf la monture : `is_passenger` rend toujours `None`
/// chez le client, qui la lit par `vehicle` ; à défaut, le serveur envoie un vent nul (`en_selle`).
/// La prudence sur ce point coupait toute poussée (essai en jeu du 17/12).
pub fn peut_etre_pousse(c: &Corps) -> bool {
    let non = |v: Option<bool>| v == Some(false);
    non(c.spectateur)
        && non(c.creatif)
        && !c.vol
        && c.monde_principal
        && c.passager != Some(true)
        && non(c.eau)
        && non(c.lave)
        && non(c.echelle)
        && non(c.elytres)
        && non(c.lit)
        && c.sante.is_some_and(|h| h > 0.0)
}

/// Le vent que le HUD affiche : celui du jour, ou celui de la tempête reçue s'il est plus fort
/// (essai en jeu du 17/12 : « Vent 11 km/h » par une tempête de 182 km/h).
pub fn vent_affiche(vent_du_jour: f32, recu: &VentJoueur) -> f32 {
    let tempete = if recu.kmh.is_finite() { recu.kmh } else { 0.0 };
    vent_du_jour.max(tempete)
}

/// Le régime de vent d'un biome : comment il prend le vent en tempête (le nom `Exposition` est
/// celui du ressenti, `climat::Exposition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    /// Vent fort en tempête, à toute altitude.
    Expose,
    /// Vent modéré en tempête, fort au-dessus de `ALTITUDE_BIOMES_HAUTS`.
    Altitude,
    /// Tous les autres biomes de surface : vent modéré en tempête, fort au-dessus de
    /// `ALTITUDE_TOUS`.
    Ordinaire,
    /// Jamais de vent qui pousse.
    Abrite,
}

const EXPOSE: [&str; 14] = [
    "windswept_hills",
    "windswept_gravelly_hills",
    "windswept_forest",
    "windswept_savanna",
    "stony_peaks",
    "jagged_peaks",
    "frozen_peaks",
    "snowy_slopes",
    "stony_shore",
    "snowy_plains",
    "ice_spikes",
    "desert",
    "badlands",
    "eroded_badlands",
];
const ALTITUDE: [&str; 3] = ["meadow", "grove", "cherry_grove"];
const ABRITE: [&str; 23] = [
    // Jungles, forêts denses, marais : le couvert arrête le vent.
    "jungle",
    "sparse_jungle",
    "bamboo_jungle",
    "dark_forest",
    "pale_garden",
    "old_growth_pine_taiga",
    "old_growth_spruce_taiga",
    "swamp",
    "mangrove_swamp",
    // La savane : arbres épars, herbes hautes.
    "savanna",
    "savanna_plateau",
    // Grottes.
    "deep_dark",
    "dripstone_caves",
    "lush_caves",
    // Nether et End.
    "nether_wastes",
    "crimson_forest",
    "warped_forest",
    "soul_sand_valley",
    "basalt_deltas",
    "the_end",
    "end_highlands",
    "end_midlands",
    "end_barrens",
];

/// Le régime d'un biome, d'après son identifiant (`minecraft:windswept_hills`). Un biome d'un
/// autre mod est ordinaire. Les biomes du Nether, de l'End et des grottes sont abrités par leur nom
/// aussi : un pack de données peut les placer à la surface du monde principal. Tous les océans et
/// toutes les plages sont exposés, et les badlands boisées comme les autres.
pub fn regime(biome: &str) -> Regime {
    let (espace, nom) = biome.split_once(':').unwrap_or(("minecraft", biome));
    if espace != "minecraft" {
        return Regime::Ordinaire;
    }
    if EXPOSE.contains(&nom) || nom.ends_with("badlands") || nom.ends_with("ocean") || nom.ends_with("beach") {
        Regime::Expose
    } else if ALTITUDE.contains(&nom) {
        Regime::Altitude
    } else if ABRITE.contains(&nom) || nom == "small_end_islands" || nom == "the_void" {
        Regime::Abrite
    } else {
        Regime::Ordinaire
    }
}

/// Part du vent de la tempête qu'un lieu reçoit : toute dans un biome exposé, la moitié ailleurs
/// en surface jusqu'à l'altitude, avant le bonus des hauteurs.
pub const FORT: f32 = 1.0;
pub const MODERE: f32 = 0.5;
/// Les biomes d'altitude (prairie, bosquet, cerisaie) prennent tout le vent de Y 100 à Y 130.
pub const ALTITUDE_BIOMES_HAUTS: (f64, f64) = (100.0, 130.0);
/// Tout biome de surface le prend de Y 140 à Y 170, et 30 % de plus au sommet.
pub const ALTITUDE_TOUS: (f64, f64) = (140.0, 170.0);
pub const BONUS_DES_SOMMETS: f32 = 0.3;
/// Sous le niveau de la mer moins quelques blocs, rien ne pousse (fond de vallée, ravin).
pub const SOUS_LA_MER: f64 = 4.0;

/// Le vent ne pousse qu'à partir de 90 km/h (décision de Kolann du 16/12/2026) ; une tempête
/// souffle au plus à 200 km/h. La force est proportionnelle au vent : 1 à 90 km/h, 2,2 à 200.
pub const SEUIL_KMH: f32 = 90.0;
pub const TEMPETE_MAX_KMH: f32 = 200.0;
/// Plafond de la force, difficulté et réglage compris : 200 km/h au sommet (×1,3), en difficile.
pub const FORCE_MAX: f32 = 4.0;

/// Part de 0 à 1 de `y` entre `bas` et `haut`.
fn part(y: f64, (bas, haut): (f64, f64)) -> f32 {
    if !y.is_finite() {
        return 0.0;
    }
    ((y - bas) / (haut - bas)).clamp(0.0, 1.0) as f32
}

/// Une tempête de vent dans la journée : son vent le plus fort, en km/h, et ses bornes en fraction
/// du jour (0 à 1, comme `ContexteMonde::fraction_jour`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempete {
    pub pic: f32,
    pub debut: f32,
    pub fin: f32,
}

/// La graine des rafales envoyée au client, tirée de la graine du monde par un mélange salé : elle
/// ne laisse lire aucun bit de la graine du monde (un simple repli `graine ^ graine >> 32` en
/// donnait 32 bits de relation à tout client).
pub fn graine_des_rafales(graine_monde: u64) -> u32 {
    let mut h = Hasard::new(graine_monde ^ 0x5241_4641_4C45_5321);
    h.suivant();
    (h.suivant() >> 32) as u32
}

/// La tempête du jour, s'il y en a une : tirée de la graine du monde et du jour, seulement par
/// temps de dépression ou d'orage ; une sur quatre de ces journées (une sur cinq pour l'orage),
/// moitié plus en automne et en hiver. Son vent le plus fort va de 90 à 200 km/h, plus souvent
/// bas ; elle dure de 2 à 6 heures.
pub fn tempete_du_jour(graine: u64, jour: i64, saison: Saison, meteo: &MeteoJour) -> Option<Tempete> {
    let chance = match meteo.ciel {
        Ciel::Depression => 0.25,
        Ciel::Orage => 0.2,
        _ => return None,
    } * if matches!(saison, Saison::Automne | Saison::Hiver) { 1.5 } else { 1.0 };
    let mut h = Hasard::new(graine ^ (jour as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x0054_454D_5045_5445);
    if h.fraction() >= chance {
        return None;
    }
    let u = h.fraction();
    let pic = SEUIL_KMH + (TEMPETE_MAX_KMH - SEUIL_KMH) * u * u;
    let duree = h.entre(2.0 / 24.0, 6.0 / 24.0);
    let debut = h.entre(0.05, 0.95 - duree);
    Some(Tempete { pic, debut, fin: debut + duree })
}

/// Le vent de la tempête à un moment du jour, en km/h : il monte pendant le premier tiers, tient,
/// et retombe pendant le dernier tiers ; 0 hors de la tempête.
pub fn vent_de_tempete(t: &Tempete, fraction: f32) -> f32 {
    if !fraction.is_finite() || fraction <= t.debut || fraction >= t.fin {
        return 0.0;
    }
    let x = (fraction - t.debut) / (t.fin - t.debut);
    let rampe = |v: f32| {
        let v = (v * 3.0).clamp(0.0, 1.0);
        v * v * (3.0 - 2.0 * v)
    };
    t.pic * rampe(x).min(rampe(1.0 - x))
}

/// La part du vent de la tempête qu'un lieu reçoit, de 0 (biome abrité, fond de vallée) à 1,3.
/// `y` : l'altitude du joueur.
pub fn part_du_lieu(biome: &str, y: f64, altitude_mer: f32) -> f32 {
    let regime = regime(biome);
    if regime == Regime::Abrite || !y.is_finite() || y < altitude_mer as f64 - SOUS_LA_MER {
        return 0.0;
    }
    let haut = match regime {
        Regime::Expose => 1.0,
        Regime::Altitude => part(y, ALTITUDE_BIOMES_HAUTS),
        _ => part(y, ALTITUDE_TOUS),
    };
    (MODERE + (FORT - MODERE) * haut) * (1.0 + BONUS_DES_SOMMETS * part(y, ALTITUDE_TOUS))
}

/// Le vent de la tempête au lieu, en km/h : sa part du lieu, sans dépasser 200 km/h, le plus fort
/// vent du mod (revue F5) ; au sommet, il y atteint ce plafond plus tôt.
pub fn vent_de_tempete_au_lieu(tempete_kmh: f32, biome: &str, y: f64, altitude_mer: f32) -> f32 {
    (tempete_kmh * part_du_lieu(biome, y, altitude_mer)).clamp(0.0, TEMPETE_MAX_KMH)
}

/// La force de la poussée, proportionnelle au vent du lieu (1 à 90 km/h), multipliée par le
/// coefficient du climat de la difficulté (`Difficulte::amplitude_climat` : ×1, ×1,2, ×1,4) et par
/// le réglage `[vent] force`, bornée à `FORCE_MAX`. 0 sous 90 km/h, si le vent est coupé
/// (`[vent] actif`) ou le module Météo éteint.
pub fn force(vent_kmh: f32, r: &Reglages) -> f32 {
    if !r.vent_souffle() || !vent_kmh.is_finite() || vent_kmh < SEUIL_KMH {
        return 0.0;
    }
    (vent_kmh / SEUIL_KMH * r.difficulte.amplitude_climat() * r.force_vent).clamp(0.0, FORCE_MAX)
}

/// Le vent dominant d'une saison, d'où il vient : d'ouest, un peu sud-ouest au printemps et à
/// l'automne, nord-ouest l'été.
fn dominant(saison: Saison) -> f32 {
    match saison {
        Saison::Printemps => 250.0,
        Saison::Ete => 290.0,
        Saison::Automne => 240.0,
        Saison::Hiver => 270.0,
    }
}

/// L'écart du jour au vent dominant, jusqu'à ± 60° : tiré de la direction de la météo du jour
/// (`MeteoJour::direction`, déterministe par la graine du monde).
pub const ECART_DU_JOUR: f32 = 60.0;

/// D'où vient le vent un jour donné, en degrés.
pub fn cap_du_jour(saison: Saison, meteo: &MeteoJour) -> f32 {
    let d = if meteo.direction.is_finite() { meteo.direction.rem_euclid(360.0) } else { 180.0 };
    (dominant(saison) + (d / 360.0 - 0.5) * 2.0 * ECART_DU_JOUR).rem_euclid(360.0)
}

/// D'où vient le vent à la fraction `fraction` (0 à 1) de la journée : il tourne lentement de celui
/// du jour vers celui du lendemain, par le plus court chemin. Ni saut à minuit, ni hasard.
pub fn cap(aujourd_hui: f32, demain: f32, fraction: f32) -> f32 {
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    let lisse = f * f * (3.0 - 2.0 * f);
    let ecart = (demain - aujourd_hui + 540.0).rem_euclid(360.0) - 180.0;
    let c = (aujourd_hui + ecart * lisse).rem_euclid(360.0);
    if c.is_finite() { c } else { 0.0 }
}

/// Vers où pousse un vent qui vient de `cap` : (x, z) unitaire. Nord : z négatif ; est : x positif.
pub fn vers(cap: f32) -> (f64, f64) {
    let a = (cap as f64).to_radians();
    (-a.sin(), a.cos())
}

/// Les huit directions, du nord dans le sens des aiguilles d'une montre : l'indice d'un cap.
pub fn rose(cap: f32) -> usize {
    let c = if cap.is_finite() { cap.rem_euclid(360.0) } else { 0.0 };
    (((c + 22.5) / 45.0) as usize) % 8
}

/// Durée d'un pas de rafale, en tics : 4 s.
pub const PAS_RAFALE: i64 = 80;
/// Au-delà de ce coefficient, une rafale.
pub const SEUIL_RAFALE: f32 = 1.2;
/// Une rafale est annoncée (son, poussière) ce nombre de tics avant de dépasser `SEUIL_RAFALE`.
pub const AVANCE_ANNONCE: i64 = 30;

fn valeur_rafale(graine: u32, pas: i64) -> f32 {
    let mut h = Hasard::new((graine as u64) ^ (pas as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5241_4641);
    // Sept pas sur dix, un vent égal ; trois sur dix, une rafale.
    if h.fraction() < 0.7 { h.entre(0.6, 1.0) } else { h.entre(1.25, 1.6) }
}

/// Le coefficient de rafale au tic `tic` du monde, de 0,6 à 1,6 : il glisse d'une valeur à l'autre
/// tous les `PAS_RAFALE` tics, sans à-coup. Déterministe : le même pour tous ceux qui ont la graine.
pub fn rafale(graine: u32, tic: i64) -> f32 {
    let pas = tic.div_euclid(PAS_RAFALE);
    let f = tic.rem_euclid(PAS_RAFALE) as f32 / PAS_RAFALE as f32;
    let lisse = f * f * (3.0 - 2.0 * f);
    let (a, b) = (valeur_rafale(graine, pas), valeur_rafale(graine, pas.saturating_add(1)));
    a + (b - a) * lisse
}

/// Une rafale passera `SEUIL_RAFALE` dans `AVANCE_ANNONCE` tics : c'est le tic de l'annoncer (une
/// fois par rafale).
pub fn rafale_a_annoncer(graine: u32, tic: i64) -> bool {
    let t = tic.saturating_add(AVANCE_ANNONCE);
    rafale(graine, t.saturating_sub(1)) < SEUIL_RAFALE && rafale(graine, t) >= SEUIL_RAFALE
}

/// Montée de la force sentie : de 0 à 1 en 4 s ; elle retombe en 1 s. Le joueur qui sort d'un
/// abri ou voit venir la tempête n'est jamais poussé d'un coup.
pub const MONTEE_PAR_TIC: f32 = 1.0 / 80.0;
pub const DESCENTE_PAR_TIC: f32 = 1.0 / 20.0;

/// La force sentie au tic suivant, de `actuelle` vers `cible`.
pub fn lisser(actuelle: f32, cible: f32) -> f32 {
    let a = if actuelle.is_finite() { actuelle } else { 0.0 };
    let c = if cible.is_finite() { cible.clamp(0.0, FORCE_MAX) } else { 0.0 };
    if c > a { (a + MONTEE_PAR_TIC).min(c) } else { (a - DESCENTE_PAR_TIC).max(c) }
}

/// Le vent monte assez pour être annoncé : la cible pousse vraiment et la force sentie en est encore
/// loin.
pub fn montee_a_annoncer(sentie: f32, cible: f32) -> bool {
    cible >= SENSIBLE && cible - sentie > 0.3
}

/// Seuil de la poussée : en dessous, le vent ne pousse pas du tout. Au-dessus, il pousse, et la
/// poussière et le souffle le montrent toujours (revue F1 : jamais de poussée sans signe).
pub const SENSIBLE: f32 = 0.4;

/// La force qui pousse, d'après celle que le serveur envoie : rien sous `SENSIBLE`.
pub fn force_qui_pousse(force: f32) -> f32 {
    if force.is_finite() && force >= SENSIBLE { force.min(FORCE_MAX) } else { 0.0 }
}

/// Arrondis de ce qui part au client : le cap au degré, la force au centième. Le cap tourne
/// d'environ 0,15° par seconde ; sans arrondi, la pièce jointe repartirait chaque seconde (S4).
pub fn arrondi(v: VentJoueur) -> VentJoueur {
    VentJoueur {
        force: (v.force * 100.0).round() / 100.0,
        kmh: v.kmh.round(),
        cap: v.cap.round().rem_euclid(360.0),
        filet: (v.filet * 20.0).round() / 20.0,
        ..v
    }
}

/// Vent de tempête à partir duquel un filet de poussière annonce la tempête, en km/h.
pub const DEBUT_FILET: f32 = 30.0;

/// Le filet de poussière qui annonce une tempête (Kolann : « un filet annonciateur de tempête ») :
/// de 0 à 1 quand le vent de la tempête au lieu monte de `DEBUT_FILET` à `SEUIL_KMH`, et 0 dès qu'il
/// pousse (la poussière de la poussée prend le relais). Le vent ordinaire n'en donne pas : seul le
/// vent de tempête compte. 0 si le vent est coupé.
pub fn filet(vent_de_tempete_kmh: f32, r: &Reglages) -> f32 {
    if !r.vent_souffle() || !vent_de_tempete_kmh.is_finite() || vent_de_tempete_kmh >= SEUIL_KMH {
        return 0.0;
    }
    ((vent_de_tempete_kmh - DEBUT_FILET) / (SEUIL_KMH - DEBUT_FILET)).clamp(0.0, 1.0)
}

/// Accélération par tic à force 1, en blocs par tic ; vitesse que le vent donne au plus à force 1,
/// et plafond à toute force : la poussée déporte et freine, elle ne projette pas.
///
/// Kolann (17/12) : « a 200km/h marcher dois compensé à peine la marche ». La marche ajoute 0,098
/// bloc par tic au sol (d'où un pas de 0,216 avec le frottement de 0,546) ; à 200 km/h, en
/// difficulté modérée (celle par défaut), la force vaut 200/90 × 1,2 = 2,67 et le vent retire
/// `ACCELERATION_MAX` dès que la rafale passe 0,77 : face au vent, le joueur avance d'environ
/// 0,3 m/s, 1 m/s dans les creux entre deux rafales (essai en jeu du 17/12 : avec 0,034, 1,1 m/s
/// en moyenne et 2 m/s dans les creux, trop pour « à peine »).
/// Immobile, il dérive d'environ 2 m/s. Rafales et difficulté exigeante comprises, le vent ne
/// retire jamais plus que `ACCELERATION_MAX` : un joueur qui marche au sol, debout ou accroupi,
/// avance toujours un peu (revue F2, F3 de la tempête qui blesse). Sur la glace, où la marche ne
/// donne presque pas d'élan, il glisse sous le vent (revue F4 : voulu).
pub const ACCELERATION: f64 = 0.045;
pub const VITESSE_DU_VENT: f64 = 0.0375;
/// Ce que le vent retire au plus par tic : un peu moins que l'élan de la marche (0,098).
pub const ACCELERATION_MAX: f64 = 0.092;
pub const PLAFOND: f64 = 0.3;
/// Accroupi, le joueur ne prend plus que cette part de la poussée (et de `ACCELERATION_MAX`) : la
/// marche accroupie donne 0,3 de l'élan, il avance donc encore contre le vent (revue F2).
pub const PART_ACCROUPI: f32 = 0.25;
/// En l'air (saut, chute), la moitié : le frottement de l'air (0,91) laisse la vitesse bien plus
/// longtemps que celui du sol (0,546), et un saut ne doit pas emporter le joueur (revue E3).
pub const PART_EN_L_AIR: f32 = 0.5;

/// Le joueur est en l'air, d'après sa vitesse verticale au début du tic : au sol, le jeu y laisse
/// la gravité d'un tic (-0,0784). Le client ne lit pas « au sol » (côté serveur seulement).
pub fn en_l_air(vitesse_verticale: f64) -> bool {
    vitesse_verticale.is_finite() && !(-0.1..=0.001).contains(&vitesse_verticale)
}

/// La vitesse du joueur après un tic de vent : la poussée l'accélère dans le sens du vent tant
/// qu'il va moins vite que lui ; à contre-vent, elle le freine. La vitesse verticale ne change pas.
pub fn poussee(vitesse: [f64; 3], cap: f32, force: f32, accroupi: bool) -> [f64; 3] {
    let part = if accroupi { PART_ACCROUPI } else { 1.0 };
    let f = force * part * if en_l_air(vitesse[1]) { PART_EN_L_AIR } else { 1.0 };
    if !f.is_finite() || f <= 0.0 || !cap.is_finite() || vitesse.iter().any(|v| !v.is_finite()) {
        return vitesse;
    }
    let f = f.min(FORCE_MAX) as f64;
    let (dx, dz) = vers(cap);
    let limite = (VITESSE_DU_VENT * f).min(PLAFOND);
    let dans_le_vent = vitesse[0] * dx + vitesse[2] * dz;
    if dans_le_vent >= limite {
        return vitesse;
    }
    let a = (ACCELERATION * f).min(ACCELERATION_MAX * part as f64).min(limite - dans_le_vent);
    [vitesse[0] + dx * a, vitesse[1], vitesse[2] + dz * a]
}

/// Le vent de tempête qui commence à blesser, en km/h (Kolann : « entre 150 et 200 il faudrai
/// prendre des dégat », puis « entre 150 et 200 les joueurs doivent se cacher »).
pub const BLESSE_DES_KMH: f32 = 150.0;
/// Dégâts par seconde, en points de vie (un cœur = 2) : un demi-cœur toutes les 4 s à 150 km/h, un
/// cœur toutes les 2 s à 200 km/h et au-delà. Sans armure, en difficulté modérée, la vie entière
/// tient 80 s à 150 km/h et 20 s à 200 km/h : de quoi trouver un abri, pas de quoi rester dehors.
pub const DEGATS_DEBUT: f32 = 0.25;
pub const DEGATS_MAX: f32 = 1.0;
/// Accroupi, le joueur ne prend que cette part des dégâts.
pub const PART_DEGATS_ACCROUPI: f32 = 0.5;

/// Les dégâts par seconde de la tempête à découvert, selon son vent au lieu : rien sous
/// `BLESSE_DES_KMH`, puis de `DEGATS_DEBUT` à `DEGATS_MAX` à `TEMPETE_MAX_KMH`, sans plus au-delà.
/// L'armure les réduit comme un coup ordinaire (type `realistic_survival:tempete`).
pub fn degats_par_seconde(vent_de_tempete_kmh: f32, accroupi: bool) -> f32 {
    if !vent_de_tempete_kmh.is_finite() || vent_de_tempete_kmh < BLESSE_DES_KMH {
        return 0.0;
    }
    let u = ((vent_de_tempete_kmh - BLESSE_DES_KMH) / (TEMPETE_MAX_KMH - BLESSE_DES_KMH)).min(1.0);
    (DEGATS_DEBUT + (DEGATS_MAX - DEGATS_DEBUT) * u) * if accroupi { PART_DEGATS_ACCROUPI } else { 1.0 }
}

/// La réserve de dégâts après une seconde de plus, et ce qui part : des points entiers (un
/// demi-cœur au moins), le reste attend. À l'abri, la réserve baisse de `DEGATS_DEBUT` par seconde :
/// passer d'un arbre à l'autre ne remet pas le compte à zéro (revue F6), mais la blessure ne
/// s'accumule pas d'une tempête à l'autre.
pub fn reserve_de_degats(reserve: f32, par_seconde: f32) -> (f32, f32) {
    let reserve = if reserve.is_finite() { reserve.max(0.0) } else { 0.0 };
    if !par_seconde.is_finite() || par_seconde <= 0.0 {
        return ((reserve - DEGATS_DEBUT).max(0.0), 0.0);
    }
    let r = reserve + par_seconde;
    let du = r.floor();
    (r - du, du)
}

/// Un mur arrête le vent jusqu'à cette distance, en blocs, du côté d'où il vient (revue E10, F12).
pub const MUR_AU_VENT: i32 = 2;

/// Les colonnes à lire pour savoir si le joueur est à découvert : la sienne, puis celles au vent,
/// jusqu'à `MUR_AU_VENT` blocs (le vent vient de `cap`).
pub fn colonnes_au_vent(position: [f64; 3], cap: f32) -> Vec<(i32, i32)> {
    // Un cap ou une position invalides : aucune colonne, donc « à l'abri » (revue C6, F12).
    if !cap.is_finite() || position.iter().any(|c| !c.is_finite()) {
        return Vec::new();
    }
    let (dx, dz) = vers(cap);
    (0..=MUR_AU_VENT)
        .map(|k| ((position[0] - dx * k as f64).floor() as i32, (position[2] - dz * k as f64).floor() as i32))
        .collect()
}

/// À découvert : rien au-dessus de la hauteur de la tête dans sa colonne (carte `MOTION_BLOCKING` :
/// feuilles et vitres comprises ; un bloc au niveau des pieds, l'eau sous un bateau, ne compte pas),
/// et pas de mur de deux blocs dans les colonnes au vent. Sa colonne pas encore lue compte comme un
/// abri (prudence). Même règle pour la poussée (client) et pour les dégâts (serveur).
pub fn a_decouvert(pieds: i32, hauteurs: &[Option<i32>]) -> bool {
    match hauteurs.split_first() {
        Some((Some(ici), au_vent)) => {
            pieds.saturating_add(1) >= *ici
                && au_vent.iter().all(|h| h.is_none_or(|h| h < pieds.saturating_add(2)))
        }
        _ => false,
    }
}

/// Comment se dit la force du vent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Niveau {
    Nul,
    Faible,
    Modere,
    Fort,
    Violent,
}

impl Niveau {
    /// D'après le vent en km/h (à peu près l'échelle de Beaufort) : violent dès qu'il pousse.
    pub fn de(kmh: f32) -> Niveau {
        match kmh {
            k if !k.is_finite() || k < 6.0 => Niveau::Nul,
            k if k < 29.0 => Niveau::Faible,
            k if k < 50.0 => Niveau::Modere,
            k if k < SEUIL_KMH => Niveau::Fort,
            _ => Niveau::Violent,
        }
    }

    /// Le nom de la clé de son texte (`vent_niveau_*`).
    pub fn cle(self) -> &'static str {
        match self {
            Niveau::Nul => "vent_niveau_nul",
            Niveau::Faible => "vent_niveau_faible",
            Niveau::Modere => "vent_niveau_modere",
            Niveau::Fort => "vent_niveau_fort",
            Niveau::Violent => "vent_niveau_violent",
        }
    }
}

/// Les couleurs des `MapColor` du jeu (`MapColor.col`), par numéro : la teinte d'un bloc vu de loin.
const COULEURS_DE_CARTE: [u32; 62] = [
    0x000000, 0x7FB238, 0xF7E9A3, 0xC7C7C7, 0xFF0000, 0xA0A0FF, 0xA7A7A7, 0x007C00, 0xFFFFFF, 0xA4A8B8,
    0x976D4D, 0x707070, 0x4040FF, 0x8F7748, 0xFFFCF5, 0xD87F33, 0xB24CD8, 0x6699D8, 0xE5E533, 0x7FCC19,
    0xF27FA5, 0x4C4C4C, 0x999999, 0x4C7F99, 0x7F3FB2, 0x334CB2, 0x664C33, 0x667F33, 0x993333, 0x191919,
    0xFAEE4D, 0x5CDBD5, 0x4A80FF, 0x00D93A, 0x815631, 0x700200, 0xD1B1A1, 0x9F5224, 0x95576C, 0x706C8A,
    0xBA8524, 0x677535, 0xA04D4E, 0x392923, 0x876B62, 0x575C5C, 0x7A4958, 0x4C3E5C, 0x4C3223, 0x4C522A,
    0x8E3C2E, 0x251610, 0xBD3031, 0x943F61, 0x5C191D, 0x167E86, 0x3A8E8C, 0x562C3E, 0x14B485, 0x646464,
    0xD8AF93, 0x7FA796,
];

/// La terre (`MapColor.DIRT`) : ce que le vent soulève d'un sol couvert d'herbe ou de plantes.
pub const TEINTE_TERRE: u32 = 0x976D4D;
/// Une poussière grise, quand le sol ne dit rien (bloc inconnu, eau).
pub const TEINTE_PAR_DEFAUT: u32 = 0xA8A296;

/// La teinte de la poussière qu'un sol de couleur `map_color` (`BlockState.getMapColor`) donne au
/// vent : sable, terre, neige, pierre… Sur l'herbe et les plantes, c'est la terre qui vole, pas le
/// vert ; sans couleur, sur l'eau ou pour un numéro inconnu, `None` (quatrième passe). Ce qui
/// n'est pas un sol meuble (laine, feu, glace, métal, laines et bétons de couleur, or, diamant,
/// lapis, émeraude) donne la poussière grise par défaut (revue E6) ; les terres cuites restent,
/// pour les badlands.
pub fn teinte_du_sol(map_color: u8) -> Option<u32> {
    match map_color {
        0 | 12 => None,
        c if est_vegetation(c) => Some(TEINTE_TERRE),
        3..=6 | 15..=18 | 20 | 23..=25 | 28..=33 => Some(TEINTE_PAR_DEFAUT),
        n => COULEURS_DE_CARTE.get(n as usize).copied(),
    }
}

/// Herbe, plantes, feuillage, vert clair, vert : le vent soulève la terre dessous, pas le vert.
pub fn est_vegetation(map_color: u8) -> bool {
    matches!(map_color, 1 | 7 | 19 | 27)
}

/// Le vent qui entre dans le ressenti, en km/h : le plus fort du vent du jour et de la tempête au
/// lieu (quatrième passe). Il ne compte qu'à découvert, ciel visible (le couvert des arbres ou un toit
/// le coupe, revue F1), et dans le monde principal, comme la poussée (revue cyber C1) : ailleurs, 0,
/// pour que le HUD, qui le cite comme cause, suive la règle du ressenti (revues du vent brûlant).
pub fn vent_ressenti(du_jour: f32, tempete: f32, ciel_visible: bool, monde_principal: bool) -> f32 {
    if ciel_visible && monde_principal { du_jour.max(tempete) } else { 0.0 }
}

/// Une teinte `0xRRGGBB` plus claire ou plus sombre de `nuance` (-1 à 1, ±15 %), pour que les
/// grains ne soient pas tous pareils (le jeu en varie encore chaque canal de ±12 %). Une teinte très
/// claire (neige, sable clair) ne s'éclaircit pas : elle se perdrait sur le sol blanc (revue E5).
pub fn rgb(teinte: u32, nuance: f32) -> u32 {
    let nuance = if nuance.is_finite() { nuance.clamp(-1.0, 1.0) } else { 0.0 };
    let claire = [16, 8, 0].iter().all(|d| (teinte >> d) & 0xFF >= 0xE0);
    let f = 1.0 + 0.15 * if claire { -nuance.abs() } else { nuance };
    let canal = |decalage: u32| ((((teinte >> decalage) & 0xFF) as f32 * f).round().clamp(0.0, 255.0) as u32) << decalage;
    canal(16) | canal(8) | canal(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::reglages::Difficulte;

    const MER: f32 = 63.0;

    #[test]
    fn les_biomes_prennent_le_vent_qu_on_attend() {
        for b in [
            "minecraft:windswept_hills",
            "minecraft:stony_peaks",
            "minecraft:stony_shore",
            "windswept_savanna",
            "minecraft:ocean",
            "minecraft:deep_frozen_ocean",
            "minecraft:warm_ocean",
            "minecraft:beach",
            "minecraft:snowy_beach",
            "minecraft:ice_spikes",
            "minecraft:desert",
            "minecraft:badlands",
            "minecraft:wooded_badlands",
        ] {
            assert_eq!(regime(b), Regime::Expose, "{b}");
        }
        for b in ["minecraft:meadow", "minecraft:grove", "minecraft:cherry_grove"] {
            assert_eq!(regime(b), Regime::Altitude, "{b}");
        }
        for b in ["minecraft:jungle", "minecraft:dark_forest", "minecraft:mangrove_swamp", "minecraft:savanna", "minecraft:deep_dark", "minecraft:nether_wastes", "minecraft:the_end", "minecraft:small_end_islands"] {
            assert_eq!(regime(b), Regime::Abrite, "{b}");
        }
        for b in ["minecraft:plains", "minecraft:forest", "minecraft:taiga", "autremod:jungle"] {
            assert_eq!(regime(b), Regime::Ordinaire, "{b}");
        }
    }

    #[test]
    fn la_part_du_lieu_selon_le_biome_et_l_altitude() {
        for b in ["minecraft:windswept_hills", "minecraft:ocean", "minecraft:desert", "minecraft:badlands"] {
            assert!((part_du_lieu(b, 70.0, MER) - FORT).abs() < 1e-5, "{b}");
        }
        assert!((part_du_lieu("minecraft:plains", 70.0, MER) - MODERE).abs() < 1e-5);
        assert!((part_du_lieu("minecraft:meadow", 95.0, MER) - MODERE).abs() < 1e-5);
        assert!((part_du_lieu("minecraft:meadow", 135.0, MER) - FORT).abs() < 1e-5);
        assert!((part_du_lieu("minecraft:plains", 135.0, MER) - MODERE).abs() < 1e-5, "un biome ordinaire : à partir de Y 140");
        assert!((part_du_lieu("minecraft:taiga", 175.0, MER) - 1.3).abs() < 1e-5, "sommet : 30 % de plus");
        assert!((part_du_lieu("minecraft:stony_peaks", 175.0, MER) - 1.3).abs() < 1e-5);
        assert_eq!(part_du_lieu("minecraft:dark_forest", 90.0, MER), 0.0, "jamais");
        assert_eq!(part_du_lieu("minecraft:jungle", 200.0, MER), 0.0, "jamais, même en altitude");
        assert_eq!(part_du_lieu("minecraft:savanna", 90.0, MER), 0.0);
    }

    #[test]
    fn le_vent_ne_pousse_qu_a_partir_de_90_km_h_et_en_proportion() {
        let r = Reglages { difficulte: Difficulte::Accessible, ..Reglages::default() };
        assert_eq!(force(89.0, &r), 0.0);
        assert!((force(90.0, &r) - 1.0).abs() < 1e-5);
        assert!((force(180.0, &r) - 2.0).abs() < 1e-5, "deux fois plus de vent, deux fois plus de force");
        assert!((force(200.0, &r) - 200.0 / 90.0).abs() < 1e-5);
        // Réglage bas : sous 0,4, la poussée ne commence qu'au-delà de 90 km/h (F7).
        let bas = Reglages { force_vent: 0.3, ..r.clone() };
        assert_eq!(force_qui_pousse(force(110.0, &bas)), 0.0);
        assert!(force_qui_pousse(force(125.0, &bas)) > 0.0);
        // Le vent du jour seul n'atteint jamais 90 km/h (`meteo::vent` : 60 km/h au plus, ×1,5 en
        // altitude) : sans tempête, rien ne pousse.
        let m = MeteoJour { vent_moyen: 60.0, ..MeteoJour::default() };
        assert!(crate::domaine::meteo::vent(&m, 0.6, 60.0) < SEUIL_KMH);
        // En altitude aussi, et de toute façon seul le vent de tempête est passé à `force` (F3).
        for f in [0.0, 0.25, 0.5, 0.6, 0.75] {
            assert!(crate::domaine::meteo::vent(&m, f, 130.0) <= SEUIL_KMH);
        }
    }

    #[test]
    fn le_vent_du_lieu_ne_depasse_pas_200_km_h() {
        assert_eq!(vent_de_tempete_au_lieu(200.0, "minecraft:jagged_peaks", 200.0, MER), TEMPETE_MAX_KMH);
        assert!((vent_de_tempete_au_lieu(120.0, "minecraft:plains", 64.0, MER) - 60.0).abs() < 1e-4);
        assert_eq!(vent_de_tempete_au_lieu(200.0, "minecraft:jungle", 200.0, MER), 0.0);
    }

    #[test]
    fn un_joueur_a_pied_est_pousse_meme_si_le_client_ignore_la_monture() {
        let a_pied = Corps {
            spectateur: Some(false),
            creatif: Some(false),
            vol: false,
            monde_principal: true,
            passager: None,
            eau: Some(false),
            lave: Some(false),
            echelle: Some(false),
            elytres: Some(false),
            lit: Some(false),
            sante: Some(20.0),
        };
        // Ce que le client lit en jeu (17/12) : `is_passenger` rend `None`.
        assert!(peut_etre_pousse(&a_pied));
        assert!(!peut_etre_pousse(&Corps { passager: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { spectateur: None, ..a_pied }), "un autre état inconnu : prudence");
        assert!(!peut_etre_pousse(&Corps { eau: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { vol: true, ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { sante: Some(0.0), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { monde_principal: false, ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { lave: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { echelle: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { elytres: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { lit: Some(true), ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { creatif: None, ..a_pied }));
        assert!(!peut_etre_pousse(&Corps { sante: None, ..a_pied }));
    }

    #[test]
    fn la_poussiere_prend_la_teinte_du_sol() {
        assert_eq!(teinte_du_sol(2), Some(0xF7E9A3), "sable");
        assert_eq!(teinte_du_sol(10), Some(TEINTE_TERRE), "terre");
        assert_eq!(teinte_du_sol(8), Some(0xFFFFFF), "neige");
        assert_eq!(teinte_du_sol(1), Some(TEINTE_TERRE), "l'herbe soulève la terre");
        assert_eq!(teinte_du_sol(7), Some(TEINTE_TERRE), "les plantes aussi");
        assert_eq!(teinte_du_sol(12), None, "eau");
        assert_eq!(teinte_du_sol(0), None);
        assert_eq!(teinte_du_sol(61), Some(0x7FA796));
        assert_eq!(teinte_du_sol(62), None, "numéro inconnu");
        assert_eq!(teinte_du_sol(255), None);
        assert_eq!(rgb(0xFF8000, 0.0), 0xFF8000);
        assert_eq!(rgb(0xFFFFFF, 1.0), 0xD9D9D9, "la neige ne s'éclaircit pas");
        assert_eq!(rgb(0xFFFFFF, -1.0), 0xD9D9D9);
        assert_eq!(rgb(0xE0E0E0, 0.0), 0xE0E0E0);
        assert_eq!(rgb(0xF0F0A0, 1.0), 0xFFFFB8, "borné à 255");
        assert_eq!(teinte_du_sol(4), Some(TEINTE_PAR_DEFAUT), "pas de poussière rouge sur le feu");
        assert_eq!(teinte_du_sol(5), Some(TEINTE_PAR_DEFAUT), "ni mauve sur la glace");
        assert_eq!(teinte_du_sol(16), Some(TEINTE_PAR_DEFAUT), "ni magenta sur la laine");
        assert_eq!(teinte_du_sol(36), Some(COULEURS_DE_CARTE[36]), "la terre cuite des badlands reste");
        assert_eq!(rgb(0x808080, -1.0), 0x6D6D6D);
        assert_eq!(rgb(0x808080, f32::NAN), 0x808080);
        assert_eq!(rgb(0xFFFFFFFF, 0.0), 0xFFFFFF, "l'alpha ne passe pas");
    }

    #[test]
    fn le_hud_affiche_le_vent_de_la_tempete() {
        let recu = VentJoueur { kmh: 182.0, ..VentJoueur::default() };
        assert_eq!(vent_affiche(11.0, &recu), 182.0);
        assert_eq!(vent_affiche(11.0, &VentJoueur::default()), 11.0);
        assert_eq!(vent_affiche(11.0, &VentJoueur { kmh: f32::NAN, ..recu }), 11.0);
    }

    #[test]
    fn la_graine_des_rafales_ne_livre_pas_la_graine_du_monde() {
        for g in [0u64, 1, 0x0123_4567_89AB_CDEF, u64::MAX, 0xDEAD_BEEF_0000_0001] {
            assert_ne!(graine_des_rafales(g), (g ^ (g >> 32)) as u32);
            assert_ne!(graine_des_rafales(g), g as u32);
        }
        assert_eq!(graine_des_rafales(42), graine_des_rafales(42));
        assert_ne!(graine_des_rafales(42), graine_des_rafales(43));
    }

    #[test]
    fn les_tempetes_du_jour() {
        use crate::domaine::meteo::Ciel;
        let jour = |ciel| MeteoJour { ciel, ..MeteoJour::default() };
        let mut vues = 0;
        for j in 0..2000_i64 {
            assert_eq!(tempete_du_jour(7, j, Saison::Ete, &jour(Ciel::Anticyclone)), None);
            assert_eq!(tempete_du_jour(7, j, Saison::Hiver, &jour(Ciel::Brouillard)), None);
            if let Some(t) = tempete_du_jour(7, j, Saison::Hiver, &jour(Ciel::Depression)) {
                vues += 1;
                assert!((SEUIL_KMH..=TEMPETE_MAX_KMH).contains(&t.pic), "{t:?}");
                assert!(t.debut >= 0.05 && t.fin <= 0.95 + 1e-5 && t.fin - t.debut >= 2.0 / 24.0 - 1e-5, "{t:?}");
                // Le vent monte, tient son pic, retombe.
                assert_eq!(vent_de_tempete(&t, t.debut), 0.0);
                assert!((vent_de_tempete(&t, (t.debut + t.fin) / 2.0) - t.pic).abs() < 1e-3);
                assert_eq!(vent_de_tempete(&t, t.fin), 0.0);
                assert!(vent_de_tempete(&t, t.debut + (t.fin - t.debut) * 0.1) < t.pic * 0.5);
            }
        }
        // En hiver, une journée de dépression sur 2,7 environ (0,25 × 1,5).
        assert!((600..900).contains(&vues), "{vues}");
        // La même graine et le même jour : la même tempête.
        assert_eq!(tempete_du_jour(9, 3, Saison::Hiver, &jour(Ciel::Orage)), tempete_du_jour(9, 3, Saison::Hiver, &jour(Ciel::Orage)));
        assert_eq!(vent_de_tempete(&Tempete { pic: 150.0, debut: 0.2, fin: 0.4 }, f32::NAN), 0.0);
    }

    #[test]
    fn rien_ne_pousse_sous_le_niveau_de_la_mer() {
        assert_eq!(part_du_lieu("minecraft:windswept_hills", 50.0, MER), 0.0);
        assert!(part_du_lieu("minecraft:windswept_hills", 60.0, MER) > 0.0, "quelques blocs de marge");
        assert_eq!(part_du_lieu("minecraft:windswept_hills", f64::NAN, MER), 0.0);
    }

    #[test]
    fn rien_ne_pousse_sous_le_seuil_des_signes() {
        assert_eq!(force_qui_pousse(SENSIBLE - 0.01), 0.0);
        assert_eq!(force_qui_pousse(SENSIBLE), SENSIBLE);
        assert_eq!(force_qui_pousse(9.0), FORCE_MAX);
        assert_eq!(force_qui_pousse(f32::NAN), 0.0);
        // Pas de signe sous le seuil, une poussée nulle aussi (revue F1).
        assert_eq!(poussee([0.0; 3], 270.0, force_qui_pousse(0.39), false), [0.0; 3]);
    }

    #[test]
    fn la_tempete_glace_a_decouvert_dans_le_monde_principal_seulement() {
        assert_eq!(vent_ressenti(20.0, 182.0, true, true), 182.0);
        assert_eq!(vent_ressenti(20.0, 0.0, true, true), 20.0, "sans tempête, le vent du jour");
        assert_eq!(vent_ressenti(20.0, 182.0, false, true), 0.0, "sous un toit ou des arbres");
        assert_eq!(vent_ressenti(20.0, 182.0, true, false), 0.0, "ni dans le Nether ni dans l'End");
        assert_eq!(vent_ressenti(20.0, f32::NAN, true, true), 20.0);
        assert!(est_vegetation(1) && est_vegetation(27) && !est_vegetation(2));
    }

    #[test]
    fn un_filet_annonce_la_tempete_avant_qu_elle_pousse() {
        let r = Reglages::default();
        assert_eq!(filet(0.0, &r), 0.0, "pas de tempête");
        assert_eq!(filet(DEBUT_FILET, &r), 0.0);
        assert_eq!(filet(60.0, &r), 0.5);
        assert!(filet(89.9, &r) > 0.99, "il grossit jusqu'au seuil");
        assert_eq!(filet(SEUIL_KMH, &r), 0.0, "au seuil, la poussière de la poussée prend le relais");
        assert_eq!(filet(150.0, &r), 0.0);
        assert_eq!(filet(f32::NAN, &r), 0.0);
        assert_eq!(filet(f32::NEG_INFINITY, &r), 0.0);
        let coupe = Reglages { vent_actif: false, ..Reglages::default() };
        assert_eq!(filet(60.0, &coupe), 0.0, "vent coupé");
    }

    #[test]
    fn l_arrondi_ne_renvoie_pas_le_vent_chaque_seconde() {
        let v = VentJoueur { force: 1.234_56, kmh: 101.4, cap: 359.7, abri: false, graine: 3, en_selle: false, filet: 0.333 };
        let a = arrondi(v);
        assert_eq!((a.force, a.kmh, a.cap, a.graine, a.filet), (1.23, 101.0, 0.0, 3, 0.35));
        assert_eq!(arrondi(VentJoueur { cap: 270.1, ..v }), arrondi(VentJoueur { cap: 270.3, ..v }));
    }

    #[test]
    fn le_cap_ne_saute_pas_d_un_jour_a_l_autre_avec_la_vraie_meteo() {
        use crate::domaine::meteo::du_jour;
        use crate::domaine::saisons::date;
        for jour in [0_i64, 27, 28, 111, 500] {
            let (a, b, c) = (date(jour, 0.0, 28), date(jour + 1, 0.0, 28), date(jour + 2, 0.0, 28));
            let (ma, mb, mc) = (du_jour(42, &a, &b), du_jour(42, &b, &c), du_jour(42, &c, &c));
            let soir = cap(cap_du_jour(a.saison, &ma), cap_du_jour(b.saison, &mb), 1.0);
            let matin = cap(cap_du_jour(b.saison, &mb), cap_du_jour(c.saison, &mc), 0.0);
            let ecart = (soir - matin + 540.0).rem_euclid(360.0) - 180.0;
            assert!(ecart.abs() < 1e-3, "jour {jour} : {soir} puis {matin}");
        }
    }

    #[test]
    fn la_derive_reste_jouable_au_sol_et_en_l_air() {
        // Le jeu : la vitesse sert au déplacement du tic, puis le frottement la multiplie (0,546 au
        // sol, 0,91 en l'air). Le pas de marche est d'environ 0,22 bloc par tic.
        let derive = |force: f32, vy: f64, frottement: f64| {
            let mut v = [0.0, vy, 0.0];
            let mut chemin = 0.0;
            for _ in 0..200 {
                v = poussee(v, 270.0, force, false);
                chemin = v[0];
                v[0] *= frottement;
            }
            chemin
        };
        let sol_fort = derive(1.2, -0.0784, 0.546);
        let sol_violent = derive(FORCE_MAX, -0.0784, 0.546);
        assert!((0.03..0.06).contains(&sol_fort), "vent fort : {sol_fort} bloc/tic");
        // Proportionnelle au vent : au sommet (force 4), environ 3 m/s, moins que le pas d'un joueur
        // qui marche (0,22 bloc par tic) : la poussée ne projette pas.
        assert!(sol_violent <= 0.15 + 1e-9, "{sol_violent}");
        let (un, deux) = (derive(1.0, -0.0784, 0.546), derive(2.0, -0.0784, 0.546));
        assert!((deux / un - 2.0).abs() < 0.01, "{un} {deux}");
        // Un saut dure une douzaine de tics : moins d'un demi-bloc de dérive par vent fort.
        let mut v = [0.0, 0.42, 0.0];
        let mut x = 0.0;
        for _ in 0..12 {
            v = poussee(v, 270.0, 1.2, false);
            x += v[0];
            v[0] *= 0.91;
            v[1] = (v[1] - 0.08) * 0.98;
        }
        assert!(x < 0.5, "{x}");
    }

    #[test]
    fn la_difficulte_et_le_reglage_multiplient_la_force() {
        let mut r = Reglages::default();
        for (d, k) in [(Difficulte::Accessible, 1.0), (Difficulte::Moderee, 1.2), (Difficulte::Exigeante, 1.4)] {
            r.difficulte = d;
            assert!((force(90.0, &r) - k).abs() < 1e-5, "{d:?}");
        }
        r.force_vent = 0.5;
        assert!((force(90.0, &r) - 0.7).abs() < 1e-5);
        r.force_vent = 2.0;
        assert_eq!(force(200.0, &r), FORCE_MAX, "bornée");
        r.vent_actif = false;
        assert_eq!(force(90.0, &r), 0.0);
        let mut r = Reglages::default();
        r.modules.meteo = false;
        assert_eq!(force(90.0, &r), 0.0, "sans le module Météo, le temps est celui du jeu");
        assert_eq!(force(f32::NAN, &Reglages::default()), 0.0);
    }

    #[test]
    fn le_reglage_vent_se_lit_et_se_borne() {
        let (r, refus) = Reglages::depuis_texte(crate::domaine::reglages::TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty(), "{refus:?}");
        assert!(r.vent_actif && r.force_vent == 1.0);
        let (r, refus) = Reglages::depuis_texte("[vent]\nactif = false\nforce = 0.5\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.vent_actif && r.force_vent == 0.5);
        let (r, refus) = Reglages::depuis_texte("[vent]\nforce = 3\n");
        assert_eq!(refus.len(), 1, "{refus:?}");
        assert!(refus[0].contains("de 0 à 2"), "{refus:?}");
        assert_eq!(r.force_vent, 1.0, "valeur par défaut gardée");
    }

    #[test]
    fn le_cap_tourne_lentement_et_sans_saut() {
        let m = |direction| MeteoJour { direction, ..MeteoJour::default() };
        // Une direction du jour au milieu : le vent dominant de la saison.
        assert_eq!(cap_du_jour(Saison::Hiver, &m(180.0)), 270.0);
        let a = cap_du_jour(Saison::Hiver, &m(0.0));
        let b = cap_du_jour(Saison::Hiver, &m(359.0));
        assert!((a - 210.0).abs() < 1e-3 && (b - 329.67).abs() < 0.01, "{a} {b}");
        // De 350° à 10° : par le nord, pas par le sud.
        assert!((cap(350.0, 10.0, 0.5) - 0.0).abs() < 1e-3 || (cap(350.0, 10.0, 0.5) - 360.0).abs() < 1e-3);
        assert_eq!(cap(350.0, 10.0, 0.0), 350.0);
        assert!((cap(350.0, 10.0, 1.0) - 10.0).abs() < 1e-3);
        // Un tic de plus ne le fait jamais tourner de plus d'un degré.
        let mut avant = cap(200.0, 300.0, 0.0);
        for i in 1..=24_000 {
            let c = cap(200.0, 300.0, i as f32 / 24_000.0);
            assert!((c - avant).abs() < 1.0, "{i} {avant} {c}");
            avant = c;
        }
    }

    #[test]
    fn la_rose_des_vents() {
        assert_eq!(rose(0.0), 0);
        assert_eq!(rose(359.0), 0);
        assert_eq!(rose(90.0), 2);
        assert_eq!(rose(270.0), 6);
        assert_eq!(rose(300.0), 7);
        assert_eq!(rose(f32::NAN), 0);
        // Un vent d'ouest pousse vers l'est (x positif), un vent du nord vers le sud (z positif).
        let (x, z) = vers(270.0);
        assert!((x - 1.0).abs() < 1e-9 && z.abs() < 1e-9);
        let (x, z) = vers(0.0);
        assert!(x.abs() < 1e-9 && (z - 1.0).abs() < 1e-9);
    }

    #[test]
    fn les_rafales_glissent_et_s_annoncent_avant() {
        let mut avant = rafale(7, 0);
        let mut rafales = 0;
        let mut annonces = 0;
        for t in 1..20_000 {
            let r = rafale(7, t);
            assert!((0.6..=1.6).contains(&r), "{t} {r}");
            assert!((r - avant).abs() < 0.03, "pas d'à-coup : {t} {avant} {r}");
            if avant < SEUIL_RAFALE && r >= SEUIL_RAFALE {
                rafales += 1;
                assert!(rafale_a_annoncer(7, t - AVANCE_ANNONCE), "rafale du tic {t} non annoncée");
            }
            annonces += rafale_a_annoncer(7, t) as i32;
            avant = r;
        }
        assert!(rafales > 10, "{rafales}");
        // Une annonce par rafale ; celles des bords de la plage lue peuvent tomber dehors.
        assert!((annonces - rafales).abs() <= 1, "{annonces} {rafales}");
        assert_eq!(rafale(7, 1234), rafale(7, 1234), "déterministe");
        assert_ne!(rafale(7, 1234), rafale(8, 1234));
    }

    #[test]
    fn la_force_sentie_monte_lentement_et_retombe_vite() {
        let mut f = 0.0;
        for _ in 0..40 {
            f = lisser(f, 1.0);
        }
        assert!((f - 0.5).abs() < 1e-4, "{f}");
        assert!(montee_a_annoncer(0.1, 1.0) && !montee_a_annoncer(0.9, 1.0) && !montee_a_annoncer(0.0, 0.2));
        for _ in 0..20 {
            f = lisser(f, 0.0);
        }
        assert_eq!(f, 0.0);
        assert_eq!(lisser(f32::NAN, f32::INFINITY), 0.0);
    }

    #[test]
    fn la_poussee_deporte_et_freine_sans_projeter() {
        // Immobile, vent d'ouest : poussé vers l'est.
        let v = poussee([0.0, -0.08, 0.0], 270.0, 1.0, false);
        assert!(v[0] > 0.0 && v[2].abs() < 1e-9 && v[1] == -0.08);
        // Au tic suivant comme au millième, jamais plus vite que le vent.
        let mut v = [0.0, 0.0, 0.0];
        for _ in 0..1000 {
            v = poussee(v, 270.0, FORCE_MAX, false);
        }
        assert!(v[0] <= PLAFOND + 1e-12, "{v:?}");
        // À contre-vent : freiné.
        let contre = poussee([-0.2, 0.0, 0.0], 270.0, 1.0, false);
        assert!(contre[0] > -0.2);
        // Accroupi : nettement moins.
        let debout = poussee([0.0; 3], 270.0, 1.0, false)[0];
        let accroupi = poussee([0.0; 3], 270.0, 1.0, true)[0];
        assert!(accroupi < debout * 0.5, "{debout} {accroupi}");
        // Rien d'absurde ne passe.
        assert_eq!(poussee([0.1, 0.0, 0.0], 270.0, f32::NAN, false), [0.1, 0.0, 0.0]);
        assert_eq!(poussee([0.1, 0.0, 0.0], f32::NAN, 1.0, false), [0.1, 0.0, 0.0]);
        assert_eq!(poussee([0.1, 0.0, 0.0], 270.0, -1.0, false), [0.1, 0.0, 0.0]);
    }

    /// Un joueur qui marche vers `cap_marche` (élan de 0,098 bloc par tic au sol, 0,3 de cela
    /// accroupi, 1,3 en courant ; frottement de 0,546) dans le vent qui pousse vers `vers(cap_vent)` :
    /// son pas moyen dans le sens de sa marche, en blocs par tic, une fois la vitesse établie.
    fn pas(cap_marche: f32, cap_vent: f32, force: f32, elan: f64, accroupi: bool) -> f64 {
        let (mx, mz) = vers(cap_marche);
        let mut v = [0.0, -0.0784, 0.0];
        let mut parcouru = 0.0;
        for t in 0..400 {
            v = poussee(v, cap_vent, force, accroupi);
            let pas = [v[0] + mx * elan, v[2] + mz * elan];
            if t >= 200 {
                parcouru += pas[0] * mx + pas[1] * mz;
            }
            v = [pas[0] * 0.546, -0.0784, pas[1] * 0.546];
        }
        parcouru / 200.0
    }

    fn pas_moyen(cap_marche: f32, cap_vent: f32, force: f32) -> f64 {
        pas(cap_marche, cap_vent, force, 0.098, false)
    }

    #[test]
    fn a_200_km_h_la_marche_face_au_vent_compense_a_peine() {
        let r = Reglages::default();
        let f = force(200.0, &r);
        // Le vent d'ouest (270) pousse vers l'est ; marcher vers l'ouest (`vers(90)`), c'est contre lui.
        let sans_vent = pas_moyen(90.0, 270.0, 0.0);
        let contre = pas_moyen(90.0, 270.0, f);
        assert!((sans_vent - 0.216).abs() < 0.005, "{sans_vent}");
        assert!(contre > 0.0 && contre < sans_vent * 0.2, "à peine : {contre}");
        // Au plus fort d'une rafale (force 4), en exigeante : il avance encore un peu, debout comme
        // accroupi, et nettement en courant (revue F2, F3).
        for force in [f, FORCE_MAX] {
            assert!(pas(90.0, 270.0, force, 0.098, false) > 0.0, "debout, force {force}");
            assert!(pas(90.0, 270.0, force, 0.098 * 0.3, true) > 0.0, "accroupi, force {force}");
            assert!(pas(90.0, 270.0, force, 0.098 * 1.3, false) > 0.05, "en courant, force {force}");
        }
        // Dos au vent : le vent ne pousse pas plus vite que lui (2 m/s), le pas de marche ne change pas.
        let avec = pas_moyen(270.0, 270.0, f);
        assert!((avec - sans_vent).abs() < 1e-9, "{avec}");
        // Immobile : environ 2 m/s.
        let mut v = [0.0, -0.0784, 0.0];
        let mut x = 0.0;
        for t in 0..400 {
            v = poussee(v, 270.0, f, false);
            if t >= 200 {
                x += v[0];
            }
            v = [v[0] * 0.546, -0.0784, v[2] * 0.546];
        }
        let derive = x / 200.0 * 20.0;
        assert!((1.5..=2.5).contains(&derive), "dérive {derive} m/s");
        // À 150 km/h, dans un creux de rafale (0,6) : on avance encore nettement ; au plus fort, à peine.
        let a_150 = pas_moyen(90.0, 270.0, force(150.0, &r) * 0.6);
        assert!(a_150 > sans_vent * 0.25 && a_150 < sans_vent * 0.6, "{a_150}");
    }

    #[test]
    fn la_tempete_blesse_de_150_a_200_km_h() {
        assert_eq!(degats_par_seconde(149.9, false), 0.0);
        assert!((degats_par_seconde(150.0, false) - 0.25).abs() < 1e-6);
        assert!((degats_par_seconde(175.0, false) - 0.625).abs() < 1e-6);
        assert!((degats_par_seconde(200.0, false) - 1.0).abs() < 1e-6);
        assert!((degats_par_seconde(260.0, false) - 1.0).abs() < 1e-6, "plafonné");
        assert!((degats_par_seconde(200.0, true) - 0.5).abs() < 1e-6, "accroupi : moitié");
        assert_eq!(degats_par_seconde(f32::NAN, false), 0.0);
        // Un demi-cœur toutes les 4 s à 150, un cœur toutes les 2 s à 200 : la vie entière (20) en
        // 80 s puis en 20 s.
        let compte = |kmh: f32, secondes: u32| {
            let (mut r, mut total) = (0.0, 0.0);
            for _ in 0..secondes {
                let (reste, du) = reserve_de_degats(r, degats_par_seconde(kmh, false));
                r = reste;
                total += du;
            }
            total
        };
        assert_eq!(compte(150.0, 80), 20.0);
        assert_eq!(compte(200.0, 20), 20.0);
        // À l'abri, la réserve baisse sans retomber à zéro d'un coup : une seconde sous un arbre
        // toutes les 3 s n'évite pas les coups à 150 km/h (revue F6).
        assert!((reserve_de_degats(0.9, 0.0).0 - 0.65).abs() < 1e-6);
        assert_eq!(reserve_de_degats(0.1, 0.0), (0.0, 0.0));
        assert_eq!(reserve_de_degats(f32::NAN, 0.5), (0.5, 0.0));
        let (mut r, mut total) = (0.0, 0.0);
        for s in 0..120 {
            let (reste, du) = reserve_de_degats(r, if s % 3 == 2 { 0.0 } else { degats_par_seconde(150.0, false) });
            r = reste;
            total += du;
        }
        assert!(total >= 10.0, "{total}");
    }

    #[test]
    fn a_decouvert_ou_a_l_abri() {
        assert!(a_decouvert(64, &[Some(64), Some(64), Some(65)]));
        assert!(a_decouvert(62, &[Some(63), Some(63), Some(63)]), "en bateau : l'eau à hauteur des pieds");
        assert!(!a_decouvert(64, &[Some(66), Some(64), Some(64)]), "un bloc au-dessus de la tête");
        assert!(!a_decouvert(64, &[Some(70), Some(64), Some(64)]), "un toit");
        assert!(!a_decouvert(64, &[Some(64), Some(66), Some(64)]), "un mur de deux blocs au vent");
        assert!(a_decouvert(64, &[Some(64), None, None]), "colonnes au vent pas lues : rien n'y arrête");
        assert!(!a_decouvert(64, &[None, Some(64)]), "sa colonne pas lue : prudence");
        assert!(!a_decouvert(64, &[]));
        // Le vent vient de l'ouest : les colonnes au vent sont à l'ouest du joueur.
        assert_eq!(colonnes_au_vent([10.5, 64.0, 3.5], 270.0), vec![(10, 3), (9, 3), (8, 3)]);
        assert!(colonnes_au_vent([10.5, 64.0, 3.5], f32::NAN).is_empty());
        assert!(!a_decouvert(64, &colonnes_au_vent([10.5, 64.0, 3.5], f32::NAN).iter().map(|_| Some(0)).collect::<Vec<_>>()));
    }

    #[test]
    fn les_niveaux() {
        assert_eq!(Niveau::de(0.0), Niveau::Nul);
        assert_eq!(Niveau::de(15.0), Niveau::Faible);
        assert_eq!(Niveau::de(40.0), Niveau::Modere);
        assert_eq!(Niveau::de(70.0), Niveau::Fort);
        assert_eq!(Niveau::de(90.0), Niveau::Violent);
        assert_eq!(Niveau::de(f32::NAN), Niveau::Nul);
    }
}
