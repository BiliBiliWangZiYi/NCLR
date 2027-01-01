//! L'état gardé dans la sauvegarde (pièces jointes) et l'état partagé en mémoire.
//! Seul ce fichier déclare des `AttachmentType` (règle 3 de l'architecture).

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

use crate::domaine::hydratation::Soif;
use crate::domaine::maladie::Maladie;
use crate::domaine::meteo::{Ciel, MeteoJour};
use crate::domaine::nutrition::Nutrition;
use crate::domaine::reglages::Reglages;
use crate::domaine::saisons::Famille;

pub const MOD_ID: &str = "realistic_survival";

/// Borne des jours lus d'une sauvegarde (environ 2,7 millions d'années de jeu) : pas de débordement.
pub const MAX_JOURS: i64 = 1_000_000_000;

// ---------------------------------------------------------------- lecture et écriture des compounds

fn ecrire_f32(c: &mut Compound, cle: &str, v: f32) {
    c.insert(cle.into(), Tag::Float(v.to_bits()));
}

fn ecrire_i64(c: &mut Compound, cle: &str, v: i64) {
    c.insert(cle.into(), Tag::Long(v));
}

/// Lit un nombre ; une valeur absente, NaN ou infinie (sauvegarde retouchée) redonne le défaut.
fn lire_f32(c: &Compound, cle: &str, defaut: f32) -> f32 {
    let v = match c.get(&cle.into()) {
        Some(Tag::Float(b)) => f32::from_bits(*b),
        Some(Tag::Double(b)) => f64::from_bits(*b) as f32,
        Some(Tag::Int(i)) => *i as f32,
        _ => defaut,
    };
    if v.is_finite() { v } else { defaut }
}

/// Lit un nombre borné.
fn lire_borne(c: &Compound, cle: &str, defaut: f32, min: f32, max: f32) -> f32 {
    lire_f32(c, cle, defaut).clamp(min, max)
}

fn lire_i64(c: &Compound, cle: &str, defaut: i64) -> i64 {
    match c.get(&cle.into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => *v as i64,
        _ => defaut,
    }
}

// ---------------------------------------------------------------- joueur

/// Version du format de `EtatJoueur`.
const VERSION_JOUEUR: i64 = 1;

/// Le compound vient d'une version plus récente du mod : il se lit comme l'état par défaut. Le
/// client s'en sert pour ne rien montrer plutôt qu'un état inventé.
pub(crate) fn format_joueur_inconnu(c: &Compound) -> bool {
    lire_i64(c, "v", 0) > VERSION_JOUEUR
}

/// Tout ce que le mod sait d'un joueur. Calculé par le serveur, copié au client.
#[derive(Clone, Debug, PartialEq)]
pub struct EtatJoueur {
    pub t_corps: f32,
    pub mouillure: f32,
    pub acclimatation: f32,
    pub soif: Soif,
    pub nutrition: Nutrition,
    /// Maladie de l'eau souillée (§9.4).
    pub maladie: Maladie,
    /// Jour du dernier soin par une nuit au lit (-1 : jamais) : un seul par jour de jeu.
    pub jour_soin_lit: i64,
    /// Chaleur (ou fraîcheur) interne à rendre au corps, en °C, sur 60 s.
    pub chaleur_interne: f32,
    // Valeurs affichées, recalculées chaque seconde.
    pub t_amb: f32,
    pub t_res: f32,
    pub abri: bool,
    /// Dernière température intérieure connue (pièce fermée), NaN sinon.
    pub t_interieur: f32,
    // Calendrier et météo, pour le client.
    pub jour: i64,
    pub ciel: u8,
    pub vent: f32,
    pub vague: f32,
    /// Famille de climat et « sous terre » du lieu du joueur, calculés par le serveur : le client ne
    /// lit pas les biomes (G-F1).
    pub famille: u8,
    pub sous_terre: bool,
    /// Le mod a déjà dit à ce joueur que la glace se récolte à la pioche (une fois par joueur).
    pub conseil_pioche: bool,
    /// Part du sol couvert de neige autour du joueur, 0 à 100 %, comptée par le serveur (`jeu::sol`) :
    /// le client en tire la réverbération (§7.4 c, lot « sol »).
    pub neige_sol: u8,
    /// Il neige chez le joueur d'après l'air du mod (`climat::neige_ici`) alors que le jeu y
    /// dessinerait de la pluie : le client montre des flocons et atténue la pluie (arbitrage C1).
    pub neige_dessinee: bool,
    /// Le mod a déjà dit à ce joueur quand la neige tient (première neige posée près de lui, E7).
    pub conseil_neige: bool,
    /// Le ciel du jour, tel que le serveur le règle (D5 du lot « jour ») : le client dessine le même
    /// jour que celui de l'horloge, quels que soient ses propres réglages.
    pub jour_actif: bool,
    /// `amplitude_jour` du serveur, en % (0 à 100).
    pub amplitude_jour: u8,
    pub jours_par_saison: u32,
    /// Décalage du calendrier (`/survie saison fixer`), en jours.
    pub decalage: i64,
    /// Le mod a déjà dit à ce joueur que les nuits d'hiver sont longues (E2).
    pub conseil_nuit: bool,
    /// La pluie des tropiques chez le joueur, calculée par le serveur (lot « amplitudes », revue S1,
    /// F5) : un octet de drapeaux `TROPIQUES_*` et `PLUIE_MASQUEE`. Le client dessine d'après lui,
    /// pas d'après ses propres réglages.
    pub tropiques: u8,
    /// Le dernier jour du monde où le mod a annoncé l'hiver à ce joueur (revue E5) : une annonce
    /// par jour au plus. `i64::MIN` : jamais.
    pub annonce_hiver: i64,
}

/// `EtatJoueur::tropiques` : la règle des tropiques vaut chez le joueur (famille tropicale, module
/// Météo allumé sur le serveur, `meteo::tropiques`).
pub const TROPIQUES_ACTIFS: u8 = 1;
/// Les saisons du serveur sont allumées : la mousson existe.
pub const TROPIQUES_MOUSSON: u8 = 2;
/// Le mod a déjà présenté au joueur la pluie des tropiques (revue E5), une fois.
pub const TROPIQUES_CONSEIL: u8 = 0x80;
/// Lieu sec où le jeu dessinerait la pluie (rivière ou plage d'un désert ou d'une savane,
/// `climat::famille_du_lieu`) : le client la masque. Le bit 4 (gouttes de la savane) n'existe plus
/// depuis que la savane est sèche (16/12/2026) : il s'efface à la lecture.
pub const PLUIE_MASQUEE: u8 = 8;
/// Les saisons du serveur sont allumées, partout (revue S6) : le client colore la végétation
/// d'après elles, pas d'après ses propres réglages. Le bit 4 reste libre (voir `PLUIE_MASQUEE`).
pub const SAISONS_DU_SERVEUR: u8 = 0x20;
const TROPIQUES_BITS: u8 =
    TROPIQUES_ACTIFS | TROPIQUES_MOUSSON | PLUIE_MASQUEE | SAISONS_DU_SERVEUR | TROPIQUES_CONSEIL;

/// Le code de `EtatJoueur::tropiques` pour un lieu, le conseil déjà donné gardé.
pub fn code_tropiques(avant: u8, actifs: bool, saisons: bool, sec: bool) -> u8 {
    let mut c = avant & TROPIQUES_CONSEIL;
    if saisons {
        c |= SAISONS_DU_SERVEUR;
    }
    if sec && !actifs {
        c |= PLUIE_MASQUEE;
    }
    if actifs {
        c |= TROPIQUES_ACTIFS;
        if saisons {
            c |= TROPIQUES_MOUSSON;
        }
    }
    c
}

impl EtatJoueur {
    /// Le réglage du ciel envoyé par le serveur.
    pub fn reglage_jour(&self) -> crate::domaine::jour::ReglageJour {
        crate::domaine::jour::ReglageJour {
            actif: self.jour_actif,
            amplitude: self.amplitude_jour.min(100) as f32 / 100.0,
            jours_par_saison: self.jours_par_saison.clamp(1, 10_000),
        }
    }
}

/// Toutes les familles de climat, dans l'ordre de leur code (`Famille as u8`). Un test vérifie que
/// la liste suit l'énumération (contre-revue passe 5, AMP-B1 : un plafond `.min(6)` changeait la
/// savane en End).
pub const FAMILLES: [crate::domaine::saisons::Famille; 8] = {
    use crate::domaine::saisons::Famille;
    [
        Famille::Temperee,
        Famille::Froide,
        Famille::Aride,
        Famille::Tropicale,
        Famille::Ocean,
        Famille::Nether,
        Famille::End,
        Famille::Savane,
    ]
};

/// La famille d'un code connu ; `None` pour un code qu'aucune famille ne porte (sauvegarde abîmée,
/// version plus récente).
pub fn famille_connue(code: u8) -> Option<crate::domaine::saisons::Famille> {
    FAMILLES.get(code as usize).copied()
}

/// La famille de climat d'un code de `EtatJoueur::famille` : un code inconnu compte pour tempéré.
pub fn famille_depuis(code: u8) -> crate::domaine::saisons::Famille {
    famille_connue(code).unwrap_or(crate::domaine::saisons::Famille::Temperee)
}

impl Default for EtatJoueur {
    fn default() -> Self {
        EtatJoueur {
            t_corps: 37.0,
            mouillure: 0.0,
            acclimatation: 0.0,
            soif: Soif::default(),
            nutrition: Nutrition::default(),
            maladie: Maladie::default(),
            jour_soin_lit: -1,
            chaleur_interne: 0.0,
            t_amb: 20.0,
            t_res: 20.0,
            abri: false,
            t_interieur: f32::NAN,
            jour: 0,
            ciel: 0,
            vent: 0.0,
            vague: 0.0,
            famille: 0,
            sous_terre: false,
            conseil_pioche: false,
            neige_sol: 0,
            neige_dessinee: false,
            conseil_neige: false,
            jour_actif: false,
            amplitude_jour: 100,
            jours_par_saison: 28,
            decalage: 0,
            conseil_nuit: false,
            tropiques: 0,
            annonce_hiver: i64::MIN,
        }
    }
}

impl EtatJoueur {
    /// État du corps, avec la règle « graisses basses : frissons plus tôt » si la nutrition est active.
    /// Seule source de cette règle (serveur, commande et HUD l'appellent).
    pub fn etat_corps(&self, r: &Reglages) -> crate::domaine::corps::EtatCorps {
        crate::domaine::corps::etat(self.t_corps, r, self.graisses_basses(r))
    }

    /// Les graisses manquent, module nutrition actif : les frissons viennent plus tôt.
    pub fn graisses_basses(&self, r: &Reglages) -> bool {
        crate::domaine::nutrition::graisses_basses(r.modules.nutrition, &self.nutrition.jauges)
    }

    pub fn meteo(&self) -> MeteoJour {
        MeteoJour {
            ciel: Ciel::depuis_code(self.ciel),
            vent_moyen: self.vent,
            vague: self.vague,
            ..MeteoJour::default()
        }
    }

    /// Remise à neuf à la réapparition : le corps et la soif repartent, l'acclimatation et les
    /// habitudes alimentaires restent.
    pub fn reapparition(&mut self) {
        let garde = (self.acclimatation, self.nutrition.derniers.clone());
        // Le calendrier, la météo et le lieu restent : sinon le HUD et le ciel passent une seconde
        // au premier jour du printemps (G-F15).
        *self = EtatJoueur {
            acclimatation: garde.0,
            jour: self.jour,
            ciel: self.ciel,
            vent: self.vent,
            vague: self.vague,
            t_amb: self.t_amb,
            t_res: self.t_res,
            famille: self.famille,
            sous_terre: self.sous_terre,
            conseil_pioche: self.conseil_pioche,
            neige_sol: self.neige_sol,
            neige_dessinee: self.neige_dessinee,
            conseil_neige: self.conseil_neige,
            jour_actif: self.jour_actif,
            amplitude_jour: self.amplitude_jour,
            jours_par_saison: self.jours_par_saison,
            decalage: self.decalage,
            conseil_nuit: self.conseil_nuit,
            tropiques: self.tropiques,
            annonce_hiver: self.annonce_hiver,
            ..EtatJoueur::default()
        };
        self.nutrition.derniers = garde.1;
    }
}

fn encoder_joueur(e: &EtatJoueur) -> Result<Compound, AttachmentError> {
    let mut c = Compound::new();
    ecrire_i64(&mut c, "v", VERSION_JOUEUR);
    ecrire_f32(&mut c, "t_corps", e.t_corps);
    ecrire_f32(&mut c, "mouillure", e.mouillure);
    ecrire_f32(&mut c, "acclimatation", e.acclimatation);
    ecrire_f32(&mut c, "soif", e.soif.niveau);
    ecrire_f32(&mut c, "soif_reserve", e.soif.reserve);
    for (i, j) in e.nutrition.jauges.iter().enumerate() {
        ecrire_f32(&mut c, &format!("nutrition{i}"), *j);
    }
    let repas: Vec<Tag> = e
        .nutrition
        .derniers
        .iter()
        .map(|d| Tag::String(d.as_str().into()))
        .collect();
    c.insert("repas".into(), Tag::List(repas));
    ecrire_f32(&mut c, "gravite", e.maladie.gravite);
    ecrire_f32(&mut c, "incubation", e.maladie.incubation);
    ecrire_f32(&mut c, "calme", e.maladie.calme);
    ecrire_f32(&mut c, "apaise", e.maladie.apaise);
    ecrire_f32(&mut c, "minute_maladie", e.maladie.minute);
    ecrire_i64(&mut c, "maladie_avarie", e.maladie.avarie as i64);
    ecrire_i64(&mut c, "jour_soin_lit", e.jour_soin_lit);
    ecrire_f32(&mut c, "chaleur_interne", e.chaleur_interne);
    ecrire_f32(&mut c, "t_amb", e.t_amb);
    ecrire_f32(&mut c, "t_res", e.t_res);
    c.insert("abri".into(), Tag::Byte(e.abri as i8));
    ecrire_f32(&mut c, "t_interieur", e.t_interieur);
    ecrire_i64(&mut c, "jour", e.jour);
    c.insert("ciel".into(), Tag::Byte(e.ciel as i8));
    ecrire_f32(&mut c, "vent", e.vent);
    ecrire_f32(&mut c, "vague", e.vague);
    c.insert("famille".into(), Tag::Byte(e.famille as i8));
    c.insert("sous_terre".into(), Tag::Byte(e.sous_terre as i8));
    c.insert("conseil_pioche".into(), Tag::Byte(e.conseil_pioche as i8));
    c.insert("neige_sol".into(), Tag::Byte(e.neige_sol.min(100) as i8));
    c.insert("neige_dessinee".into(), Tag::Byte(e.neige_dessinee as i8));
    c.insert("conseil_neige".into(), Tag::Byte(e.conseil_neige as i8));
    c.insert("jour_actif".into(), Tag::Byte(e.jour_actif as i8));
    c.insert("amplitude_jour".into(), Tag::Byte(e.amplitude_jour.min(100) as i8));
    ecrire_i64(&mut c, "jours_par_saison", e.jours_par_saison as i64);
    ecrire_i64(&mut c, "decalage_ciel", e.decalage);
    ecrire_i64(&mut c, "annonce_hiver", e.annonce_hiver);
    c.insert("conseil_nuit".into(), Tag::Byte(e.conseil_nuit as i8));
    c.insert("tropiques".into(), Tag::Byte(e.tropiques as i8));
    Ok(c)
}

fn decoder_joueur(c: &Compound) -> Result<EtatJoueur, AttachmentError> {
    let d = EtatJoueur::default();
    // Un format plus récent que celui du mod redonne l'état par défaut plutôt que de casser.
    if format_joueur_inconnu(c) {
        return Ok(d);
    }
    let mut jauges = d.nutrition.jauges;
    for (i, j) in jauges.iter_mut().enumerate() {
        *j = lire_f32(c, &format!("nutrition{i}"), *j).clamp(0.0, 100.0);
    }
    let derniers = match c.get(&"repas".into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::String(s) => s.to_string().ok(),
                _ => None,
            })
            // Un identifiant d'objet tient en moins de 96 octets ; le reste est ignoré.
            .filter(|s| s.len() <= 96)
            .take(5)
            .collect(),
        _ => Vec::new(),
    };
    let octet = |cle: &str| match c.get(&cle.into()) {
        Some(Tag::Byte(b)) => *b as u8,
        _ => 0,
    };
    Ok(EtatJoueur {
        t_corps: lire_f32(c, "t_corps", d.t_corps).clamp(20.0, 45.0),
        mouillure: lire_f32(c, "mouillure", 0.0).clamp(0.0, 1.0),
        acclimatation: lire_f32(c, "acclimatation", 0.0).clamp(-1.0, 1.0),
        soif: Soif {
            niveau: lire_f32(c, "soif", d.soif.niveau).clamp(0.0, 20.0),
            reserve: lire_f32(c, "soif_reserve", d.soif.reserve).clamp(0.0, 20.0),
        },
        nutrition: Nutrition { jauges, derniers },
        maladie: lire_maladie(c),
        jour_soin_lit: lire_i64(c, "jour_soin_lit", -1).clamp(-1, MAX_JOURS),
        chaleur_interne: lire_borne(c, "chaleur_interne", 0.0, -5.0, 5.0),
        t_amb: lire_borne(c, "t_amb", d.t_amb, -80.0, 120.0),
        t_res: lire_borne(c, "t_res", d.t_res, -80.0, 120.0),
        abri: octet("abri") != 0,
        // NaN veut dire « pas de pièce fermée » : seule valeur non finie admise.
        t_interieur: match c.get(&"t_interieur".into()) {
            Some(Tag::Float(b)) if f32::from_bits(*b).is_finite() => {
                f32::from_bits(*b).clamp(-80.0, 120.0)
            }
            _ => f32::NAN,
        },
        jour: lire_i64(c, "jour", 0).clamp(-MAX_JOURS, MAX_JOURS),
        ciel: octet("ciel").min(3),
        vent: lire_borne(c, "vent", 0.0, 0.0, 200.0),
        vague: lire_borne(c, "vague", 0.0, -20.0, 20.0),
        // Un code inconnu est refusé : tempéré (0), jamais une autre famille par troncature (AMP-B1).
        famille: famille_connue(octet("famille")).map_or(0, |f| f as u8),
        sous_terre: octet("sous_terre") != 0,
        conseil_pioche: octet("conseil_pioche") != 0,
        neige_sol: octet("neige_sol").min(100),
        neige_dessinee: octet("neige_dessinee") != 0,
        conseil_neige: octet("conseil_neige") != 0,
        jour_actif: octet("jour_actif") != 0,
        amplitude_jour: match c.get(&"amplitude_jour".into()) {
            Some(Tag::Byte(b)) => (*b as u8).min(100),
            _ => 100,
        },
        jours_par_saison: lire_i64(c, "jours_par_saison", 28).clamp(1, 10_000) as u32,
        decalage: lire_i64(c, "decalage_ciel", 0).clamp(-MAX_JOURS, MAX_JOURS),
        annonce_hiver: lire_i64(c, "annonce_hiver", i64::MIN),
        conseil_nuit: octet("conseil_nuit") != 0,
        tropiques: octet("tropiques") & TROPIQUES_BITS,
    })
}

/// La maladie lue d'une sauvegarde. Avant elle, le mod gardait des secondes de « contamination » :
/// un joueur sauvé malade le reste, au premier stade, sans incubation.
fn lire_maladie(c: &Compound) -> Maladie {
    if c.get(&"gravite".into()).is_none() {
        let ancienne = lire_borne(c, "contamination", 0.0, 0.0, 600.0);
        return if ancienne > 0.0 {
            Maladie {
                gravite: 10.0,
                ..Maladie::default()
            }
        } else {
            Maladie::default()
        };
    }
    let m = Maladie {
        gravite: lire_borne(c, "gravite", 0.0, 0.0, 100.0),
        incubation: lire_borne(c, "incubation", 0.0, 0.0, 600.0),
        calme: lire_borne(c, "calme", 0.0, 0.0, 600.0),
        apaise: lire_borne(c, "apaise", 0.0, 0.0, 600.0),
        minute: lire_borne(c, "minute_maladie", 0.0, 0.0, 60.0),
        avarie: lire_i64(c, "maladie_avarie", 0) == 1,
    };
    if m.gravite > 0.0 {
        m
    } else {
        Maladie::default()
    }
}

pub static JOUEUR: AttachmentType<EtatJoueur> = AttachmentType {
    namespace: MOD_ID,
    name: "joueur",
    default: EtatJoueur::default,
    codec: Some(AttachmentCodec {
        encode: encoder_joueur,
        decode: decoder_joueur,
    }),
    copy_on_death: true,
    sync: true,
};

// ---------------------------------------------------------------- calendrier (niveau principal)

/// Décalage du calendrier fixé par `/survie saison fixer`, gardé sur le niveau principal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Calendrier {
    pub decalage_jours: i64,
}

pub static CALENDRIER: AttachmentType<Calendrier> = AttachmentType {
    namespace: MOD_ID,
    name: "calendrier",
    default: Calendrier::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            ecrire_i64(&mut m, "decalage", c.decalage_jours);
            Ok(m)
        },
        decode: |m| {
            if lire_i64(m, "v", 0) > 1 {
                return Ok(Calendrier::default());
            }
            Ok(Calendrier {
                decalage_jours: lire_i64(m, "decalage", 0).clamp(-MAX_JOURS, MAX_JOURS),
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// Marque de l'horloge (D7 du lot « jour ») : le mod a posé une vitesse de l'horloge dans ce monde.
/// Sans elle, le mod ne touche pas à une vitesse posée par un autre (module coupé, arrêt).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Horloge {
    pub posee_par_le_mod: bool,
}

pub static HORLOGE: AttachmentType<Horloge> = AttachmentType {
    namespace: MOD_ID,
    name: "horloge",
    default: Horloge::default,
    codec: Some(AttachmentCodec {
        encode: |h| {
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            ecrire_i64(&mut m, "posee", h.posee_par_le_mod as i64);
            Ok(m)
        },
        decode: |m| {
            if lire_i64(m, "v", 0) > 1 {
                return Ok(Horloge::default());
            }
            Ok(Horloge { posee_par_le_mod: lire_i64(m, "posee", 0) == 1 })
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- bêtes

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EtatBete {
    pub stress: f32,
    /// Moment (game_time) du dernier calcul ; 0 : jamais.
    pub dernier: i64,
    /// Dégâts dus au stress, accumulés jusqu'à un cœur entier (G-F9).
    pub degats: f32,
    /// Nourrie (râtelier ou main) jusqu'à ce tic du calendrier (A1 du lot E).
    pub nourrie_jusqua: i64,
    /// Les causes de son stress au dernier calcul (`elevage::CAUSE_*`), pour son état au clic (E1).
    pub causes: u8,
    /// Jour du calendrier où son éleveur a été prévenu de sa souffrance (E1) ; `i64::MIN` : jamais.
    pub dit_jour: i64,
}

/// Version du format de `EtatBete` (2 : nourriture, causes et avertissement, lot E après revue).
const VERSION_BETE: i64 = 2;

pub static BETE: AttachmentType<EtatBete> = AttachmentType {
    namespace: MOD_ID,
    name: "bete",
    default: || EtatBete { dit_jour: i64::MIN, ..EtatBete::default() },
    codec: Some(AttachmentCodec {
        encode: |b| {
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", VERSION_BETE);
            ecrire_f32(&mut m, "stress", b.stress);
            ecrire_i64(&mut m, "dernier", b.dernier);
            ecrire_f32(&mut m, "degats", b.degats);
            ecrire_i64(&mut m, "nourrie", b.nourrie_jusqua);
            ecrire_i64(&mut m, "causes", b.causes as i64);
            ecrire_i64(&mut m, "dit", b.dit_jour);
            Ok(m)
        },
        decode: |m| {
            // Un format plus récent que celui du mod repart de l'état par défaut (G-F15) ; la
            // version 1 n'avait que le stress, la date et les dégâts.
            if lire_i64(m, "v", 0) > VERSION_BETE {
                return Ok(EtatBete { dit_jour: i64::MIN, ..EtatBete::default() });
            }
            Ok(EtatBete {
                stress: lire_f32(m, "stress", 0.0).clamp(0.0, 100.0),
                dernier: lire_i64(m, "dernier", 0).max(0),
                degats: lire_f32(m, "degats", 0.0).clamp(0.0, 2.0),
                nourrie_jusqua: lire_i64(m, "nourrie", 0),
                causes: lire_i64(m, "causes", 0).clamp(0, u8::MAX as i64) as u8,
                dit_jour: lire_i64(m, "dit", i64::MIN),
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// Le jour du calendrier où le stress des bêtes s'est allumé dans ce monde (A2 du lot E), gardé sur
/// le niveau principal : trois jours de grâce le suivent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Elevage {
    pub depuis: Option<i64>,
}

pub static ELEVAGE: AttachmentType<Elevage> = AttachmentType {
    namespace: MOD_ID,
    name: "elevage",
    default: Elevage::default,
    codec: Some(AttachmentCodec {
        encode: |e| {
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            if let Some(d) = e.depuis {
                ecrire_i64(&mut m, "depuis", d);
            }
            Ok(m)
        },
        decode: |m| {
            // Une version inconnue garde la grâce passée : le stress reste allumé.
            if lire_i64(m, "v", 0) > 1 {
                return Ok(Elevage { depuis: Some(i64::MIN) });
            }
            Ok(Elevage {
                depuis: m.get(&"depuis".into()).map(|_| lire_i64(m, "depuis", 0).min(MAX_JOURS)),
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- cultures (par chunk)

/// Au plus tant d'entrées par chunk : au-delà, une culture de plus n'est pas suivie.
pub const MAX_CULTURES_PAR_CHUNK: usize = 1024;

/// Pour chaque culture du chunk privée de ciel : le moment (game_time) où elle l'a perdu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CulturesSansCiel {
    pub depuis: HashMap<[i32; 3], i64>,
    /// Pièce jointe d'une version plus récente du mod : gardée telle quelle et réécrite à
    /// l'identique ; le mod n'y écrit rien (revue de la passe 5, P5-C-M1).
    pub inconnu: Option<Compound>,
}

pub static CULTURES: AttachmentType<CulturesSansCiel> = AttachmentType {
    namespace: MOD_ID,
    name: "cultures",
    default: CulturesSansCiel::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(brut) = &c.inconnu {
                return Ok(brut.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            let mut liste = Vec::new();
            for (p, t) in &c.depuis {
                liste.push(Tag::LongArray(vec![
                    p[0] as i64,
                    p[1] as i64,
                    p[2] as i64,
                    *t,
                ]));
            }
            m.insert("depuis".into(), Tag::List(liste));
            Ok(m)
        },
        decode: |m| {
            let mut c = CulturesSansCiel::default();
            if lire_i64(m, "v", 0) > 1 {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            if let Some(Tag::List(l)) = m.get(&"depuis".into()) {
                for t in l {
                    if c.depuis.len() >= MAX_CULTURES_PAR_CHUNK {
                        break;
                    }
                    if let Tag::LongArray(v) = t
                        && v.len() == 4
                        && v[3] >= 0
                    {
                        let p = [v[0], v[1], v[2]]
                            .map(|x| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
                        c.depuis.insert(p, v[3]);
                    }
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- eau sur le feu (par niveau)

/// Au plus tant de bouilloires et de chaudrons qui chauffent par dimension : au-delà, un de plus
/// ne bout pas, et le journal le dit une fois (lot B).
pub const MAX_EAUX_SUR_LE_FEU: usize = 512;
/// Au plus tant de chaudrons dont le mod garde l'eau par dimension : au-delà, le plus ancien d'un
/// chunk déchargé laisse sa place (revue F13).
pub const MAX_CHAUDRONS_SUIVIS: usize = 4096;
/// Version du format de `EauxSurLeFeu`.
/// Version 3 : la date de pluie d'un chaudron est un tic du calendrier, plus un tic de jeu
/// (P5-B-m4) ; une date lue d'une version 2 est oubliée.
const VERSION_EAUX: i64 = 3;

/// L'eau des bouilloires et des chaudrons d'une dimension que le mod suit (`jeu::bouilloire`) :
/// les eaux qui chauffent et leurs secondes de feu ; les chaudrons dont l'eau est connue, avec le
/// tic où le mod l'a vue pour la dernière fois.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EauxSurLeFeu {
    pub feu: HashMap<[i32; 3], f32>,
    pub chaudrons: HashMap<[i32; 3], (crate::domaine::eau::Chaudron, i64)>,
    /// Pièce jointe d'une version plus récente du mod : gardée telle quelle et réécrite à
    /// l'identique ; le mod ne suit rien dans cette dimension (revue S11).
    pub inconnu: Option<Compound>,
}

/// Un chaudron d'eau de pluie lu d'une version 2 : croupi, comme une pluie trop ancienne.
fn migrer_pluie_v2(c: crate::domaine::eau::Chaudron) -> crate::domaine::eau::Chaudron {
    c.a_jour(i64::MAX)
}

fn position(v: &[i64]) -> [i32; 3] {
    [v[0], v[1], v[2]].map(|x| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

fn provenance_lue(i: i64) -> Option<crate::domaine::maladie::Provenance> {
    usize::try_from(i).ok().and_then(|i| crate::domaine::maladie::Provenance::TOUTES.get(i).copied())
}

pub static EAUX: AttachmentType<EauxSurLeFeu> = AttachmentType {
    namespace: MOD_ID,
    name: "eaux_sur_le_feu",
    default: EauxSurLeFeu::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(brut) = &c.inconnu {
                return Ok(brut.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", VERSION_EAUX);
            let feu = c
                .feu
                .iter()
                .map(|(p, chauffe)| {
                    let chauffe = if chauffe.is_finite() { (chauffe * 1000.0) as i64 } else { 0 };
                    Tag::LongArray(vec![p[0] as i64, p[1] as i64, p[2] as i64, chauffe])
                })
                .collect();
            m.insert("feu".into(), Tag::List(feu));
            let chaudrons = c
                .chaudrons
                .iter()
                .map(|(p, (e, vu))| {
                    let i = crate::domaine::maladie::Provenance::TOUTES
                        .iter()
                        .position(|x| *x == e.provenance)
                        .unwrap_or(0) as i64;
                    Tag::LongArray(vec![
                        p[0] as i64,
                        p[1] as i64,
                        p[2] as i64,
                        i,
                        e.niveau as i64,
                        e.pluie.unwrap_or(i64::MIN),
                        *vu,
                    ])
                })
                .collect();
            m.insert("chaudrons".into(), Tag::List(chaudrons));
            Ok(m)
        },
        decode: |m| {
            use crate::domaine::eau::Chaudron;
            use crate::domaine::maladie::Provenance;
            let mut c = EauxSurLeFeu::default();
            let version = lire_i64(m, "v", 0);
            if version > VERSION_EAUX {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            let liste = |cle: &str| match m.get(&cle.into()) {
                Some(Tag::List(l)) => l.clone(),
                _ => Vec::new(),
            };
            if version <= 1 {
                // Version 1 (lot B, première livraison) : [x, y, z, chauffe, bouillie].
                for t in liste("eaux") {
                    if let Tag::LongArray(v) = t
                        && v.len() == 5
                    {
                        if v[4] != 0 {
                            if c.chaudrons.len() < MAX_CHAUDRONS_SUIVIS {
                                let pure = Chaudron { provenance: Provenance::Pure, niveau: 0, pluie: None };
                                c.chaudrons.insert(position(&v), (pure, 0));
                            }
                        } else if c.feu.len() < MAX_EAUX_SUR_LE_FEU {
                            c.feu.insert(position(&v), (v[3].clamp(0, 10_000_000) as f32) / 1000.0);
                        }
                    }
                }
                return Ok(c);
            }
            for t in liste("feu") {
                if let Tag::LongArray(v) = t
                    && v.len() == 4
                    && c.feu.len() < MAX_EAUX_SUR_LE_FEU
                {
                    c.feu.insert(position(&v), (v[3].clamp(0, 10_000_000) as f32) / 1000.0);
                }
            }
            for t in liste("chaudrons") {
                if let Tag::LongArray(v) = t
                    && v.len() == 7
                    && c.chaudrons.len() < MAX_CHAUDRONS_SUIVIS
                    && let Some(provenance) = provenance_lue(v[3])
                {
                    let pluie = (v[5] != i64::MIN).then_some(v[5]);
                    let e = Chaudron { provenance, niveau: v[4].clamp(0, 3) as u8, pluie };
                    // Version 2 : la date de pluie est un tic de jeu, que le calendrier ne sait pas
                    // relire. L'eau de pluie est comptée croupie, à faire bouillir : le sens prudent,
                    // le même pour tous les mondes (P5-B-m4).
                    let e = if version < 3 && pluie.is_some() { migrer_pluie_v2(e) } else { e };
                    c.chaudrons.insert(position(&v), (e, v[6]));
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// Une glace entamée notée avant la revue « frigo » (version 3 et avant) : sa réserve était de
/// 50 MJ (glace), 200 MJ (compactée) ou 800 MJ (bleue). Elle prend la réserve d'aujourd'hui en
/// gardant la part déjà absorbée (`total × nouvelle / ancienne`) : une glace entamée ne repart pas
/// pleine, et sans conversion sa réserve ne serait plus reconnue, ce qui la remettrait à neuf. L'eau
/// qui gèle (réserve négative) n'a pas changé.
fn migrer_glace_v3(total: i64, reserve: i64) -> (i64, i64) {
    use crate::domaine::thermique::{RESERVE_GLACE, RESERVE_GLACE_AVANT_FRIGO};
    for facteur in [1.0f64, 4.0, 16.0] {
        let ancienne = (RESERVE_GLACE_AVANT_FRIGO as f64 * facteur).round() as i64;
        if reserve == ancienne {
            let nouvelle = (RESERVE_GLACE as f64 * facteur).round() as i64;
            let total = (total as f64 * nouvelle as f64 / ancienne as f64).round() as i64;
            return (total, nouvelle);
        }
    }
    (total, reserve)
}

/// Au plus tant de blocs de glace suivis par chunk : au-delà, un bloc de plus ne fond pas.
pub const MAX_GLACES_PAR_CHUNK: usize = 4096;

/// Pour chaque bloc de glace du chunk qui a commencé à fondre, ou source d'eau qui a commencé à
/// geler : ce qu'il a échangé et sa réserve, en joules (réserve négative pour l'eau qui gèle), et le
/// tic de jeu de la dernière note. Un bloc d'une autre sorte posé au même endroit repart de zéro.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlaceEntamee {
    pub absorbe: HashMap<[i32; 3], (i64, i64, i64)>,
    /// Pièce jointe d'une version plus récente du mod : gardée telle quelle et réécrite à
    /// l'identique ; le mod n'y écrit rien (revue de la passe 5, P5-C-M1).
    pub inconnu: Option<Compound>,
}

pub static GLACE: AttachmentType<GlaceEntamee> = AttachmentType {
    namespace: MOD_ID,
    name: "glace",
    default: GlaceEntamee::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(brut) = &c.inconnu {
                return Ok(brut.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 4);
            let liste = c
                .absorbe
                .iter()
                .map(|(p, (j, r, t))| {
                    Tag::LongArray(vec![p[0] as i64, p[1] as i64, p[2] as i64, *j, *r, *t])
                })
                .collect();
            m.insert("absorbe".into(), Tag::List(liste));
            Ok(m)
        },
        decode: |m| {
            let mut c = GlaceEntamee::default();
            // Version 1 (kilojoules, sans réserve) : la fonte repart de zéro. Version 2 : sans date,
            // comptée du tic zéro. Versions 2 et 3 : réserves d'avant la revue « frigo », converties
            // en gardant la part déjà fondue (`migrer_glace_v3`).
            let version = lire_i64(m, "v", 0);
            if version > 4 {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            if !(2..=4).contains(&version) {
                return Ok(c);
            }
            let longueur = if version == 2 { 5 } else { 6 };
            if let Some(Tag::List(l)) = m.get(&"absorbe".into()) {
                for t in l {
                    if c.absorbe.len() >= MAX_GLACES_PAR_CHUNK {
                        break;
                    }
                    if let Tag::LongArray(v) = t
                        && v.len() == longueur
                        && v[3] >= 0
                        && v[4] != 0
                    {
                        let p = [v[0], v[1], v[2]]
                            .map(|x| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
                        let (total, reserve) = if version < 4 {
                            migrer_glace_v3(v[3], v[4])
                        } else {
                            (v[3], v[4])
                        };
                        c.absorbe
                            .insert(p, (total, reserve, v.get(5).copied().unwrap_or(0)));
                    }
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- sol des saisons (lot « sol »)

/// Une rangée jamais visitée, un chunk où il ne neige pas.
pub const JAMAIS: i64 = i64::MIN;

/// Ce que le sol des saisons garde d'un chunk, de taille fixe (arbitrages C2, C4, C7, C9) : pour
/// chaque rangée (z local), le tic de jeu du dernier passage ; pour chaque colonne (bit x local de
/// la rangée), la neige et la litière que le mod y a posées, et la litière qu'un joueur a nettoyée ;
/// le jour où ces nettoyages cessent de compter (premier jour de l'automne suivant) ; le tic où la
/// neige a commencé à tomber sur le chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct SolDuChunk {
    pub vu: [i64; 16],
    /// Le jour du calendrier du dernier passage de chaque rangée : un saut de date se rattrape.
    pub jour_vu: [i64; 16],
    pub neige: [u16; 16],
    pub litiere: [u16; 16],
    pub nettoye: [u16; 16],
    /// Les rangées dont la litière en place a été adoptée (un bit par rangée) : 0 pour un chunk vu
    /// avant l'adoption, qui l'adopte une fois (décision de Kolann du 16/12/2026).
    pub adoptee: u16,
    /// Les rangées dont la litière sous les branches a été adoptée (un bit par rangée). Avant la
    /// lecture sous les branches (16/12/2026), ces colonnes n'étaient pas lues : un chunk déjà vu
    /// adopte une fois leur litière, même si sa rangée est déjà adoptée.
    pub adoptee_sous_branches: u16,
    /// Les colonnes où le mod a posé la neige au sol sous la cime d'un feuillu caduc (revue E2).
    /// Absent d'une sauvegarde plus ancienne : aucune.
    pub neige_sous_feuillus: [u16; 16],
    pub nettoye_jusqu_a: i64,
    pub neige_depuis: i64,
}

impl Default for SolDuChunk {
    fn default() -> Self {
        SolDuChunk {
            vu: [JAMAIS; 16],
            jour_vu: [JAMAIS; 16],
            neige: [0; 16],
            litiere: [0; 16],
            nettoye: [0; 16],
            adoptee: 0,
            adoptee_sous_branches: 0,
            neige_sous_feuillus: [0; 16],
            nettoye_jusqu_a: JAMAIS,
            neige_depuis: JAMAIS,
        }
    }
}

fn seize<T: Copy + Default>(m: &Compound, cle: &str, lire: impl Fn(i64) -> T) -> [T; 16] {
    let mut r = [T::default(); 16];
    if let Some(Tag::LongArray(v)) = m.get(&cle.into())
        && v.len() == 16
    {
        for (i, x) in v.iter().enumerate() {
            r[i] = lire(*x);
        }
    }
    r
}

pub static SOL: AttachmentType<SolDuChunk> = AttachmentType {
    namespace: MOD_ID,
    name: "sol",
    default: SolDuChunk::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            m.insert("vu".into(), Tag::LongArray(c.vu.to_vec()));
            m.insert("jour_vu".into(), Tag::LongArray(c.jour_vu.to_vec()));
            for (cle, masque) in [
                ("neige", &c.neige),
                ("litiere", &c.litiere),
                ("nettoye", &c.nettoye),
                ("neige_sous_feuillus", &c.neige_sous_feuillus),
            ] {
                m.insert(cle.into(), Tag::LongArray(masque.iter().map(|&b| b as i64).collect()));
            }
            ecrire_i64(&mut m, "nettoye_jusqu_a", c.nettoye_jusqu_a);
            ecrire_i64(&mut m, "adoptee", c.adoptee as i64);
            ecrire_i64(&mut m, "adoptee_sous_branches", c.adoptee_sous_branches as i64);
            ecrire_i64(&mut m, "neige_depuis", c.neige_depuis);
            Ok(m)
        },
        decode: |m| {
            // Une version inconnue ou une sauvegarde abîmée repart de rien : le mod reverra le chunk.
            if lire_i64(m, "v", 0) != 1 {
                return Ok(SolDuChunk::default());
            }
            let masque = |x: i64| x.clamp(0, u16::MAX as i64) as u16;
            // Une date absente (sauvegarde d'avant le champ) ou abîmée vaut « jamais ».
            let dates = |cle: &str| match m.get(&cle.into()) {
                Some(Tag::LongArray(v)) if v.len() == 16 => seize(m, cle, |x| x),
                _ => [JAMAIS; 16],
            };
            let (vu, jour_vu) = (dates("vu"), dates("jour_vu"));
            Ok(SolDuChunk {
                vu,
                jour_vu,
                neige: seize(m, "neige", masque),
                litiere: seize(m, "litiere", masque),
                nettoye: seize(m, "nettoye", masque),
                neige_sous_feuillus: seize(m, "neige_sous_feuillus", masque),
                adoptee: lire_i64(m, "adoptee", 0).clamp(0, u16::MAX as i64) as u16,
                adoptee_sous_branches: lire_i64(m, "adoptee_sous_branches", 0).clamp(0, u16::MAX as i64) as u16,
                nettoye_jusqu_a: lire_i64(m, "nettoye_jusqu_a", JAMAIS),
                neige_depuis: lire_i64(m, "neige_depuis", JAMAIS),
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- air des pièces et foyers (lot C)

/// Au plus tant de cases d'air gardées par dimension dans la sauvegarde : au-delà, les suivantes ne
/// sont pas écrites (le journal le dit, `jeu::thermique`).
pub const MAX_CASES_D_AIR: usize = 65_536;

/// L'air des pièces closes d'une dimension qui diffère de l'air du lieu (revue F4, S2) : position,
/// air et air du dehors, en centièmes de pour cent. Une base de l'End remplie de bouteilles le reste
/// après une reconnexion ou un redémarrage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirDesPieces {
    pub cases: Vec<([i32; 3], f32, f32)>,
    /// Pièce jointe d'une version plus récente du mod : gardée telle quelle et réécrite à
    /// l'identique ; le mod n'y écrit rien (revue de la passe 5, P5-C-M1).
    pub inconnu: Option<Compound>,
}

fn centiemes(v: f32) -> i32 {
    if v.is_finite() { (v.clamp(0.0, 100.0) * 100.0).round() as i32 } else { 10_000 }
}

pub static AIR_DES_PIECES: AttachmentType<AirDesPieces> = AttachmentType {
    namespace: MOD_ID,
    name: "air_des_pieces",
    default: AirDesPieces::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(brut) = &c.inconnu {
                return Ok(brut.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            let liste = c
                .cases
                .iter()
                .take(MAX_CASES_D_AIR)
                .map(|(p, a, d)| Tag::IntArray(vec![p[0], p[1], p[2], centiemes(*a), centiemes(*d)]))
                .collect();
            m.insert("cases".into(), Tag::List(liste));
            Ok(m)
        },
        decode: |m| {
            let mut c = AirDesPieces::default();
            let version = lire_i64(m, "v", 0);
            if version > 1 {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            if version != 1 {
                return Ok(c);
            }
            if let Some(Tag::List(l)) = m.get(&"cases".into()) {
                for t in l.iter().take(MAX_CASES_D_AIR) {
                    if let Tag::IntArray(v) = t
                        && v.len() == 5
                    {
                        let air = v[3].clamp(0, 10_000) as f32 / 100.0;
                        let dehors = v[4].clamp(0, 10_000) as f32 / 100.0;
                        c.cases.push(([v[0], v[1], v[2]], air, dehors));
                    }
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// Les foyers allumés suivis d'un niveau et les secondes déjà brûlées de leur charge en cours
/// (revue F2, S5) : un redémarrage ne rend pas une charge entière.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoyersSuivis {
    pub foyers: Vec<([i32; 3], u32)>,
    /// Pièce jointe d'une version plus récente du mod : gardée telle quelle et réécrite à
    /// l'identique ; le mod n'y écrit rien (revue de la passe 5, P5-C-M1).
    pub inconnu: Option<Compound>,
}

pub static FOYERS: AttachmentType<FoyersSuivis> = AttachmentType {
    namespace: MOD_ID,
    name: "foyers",
    default: FoyersSuivis::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(brut) = &c.inconnu {
                return Ok(brut.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", 1);
            let liste = c
                .foyers
                .iter()
                .map(|(p, b)| Tag::IntArray(vec![p[0], p[1], p[2], (*b).min(i32::MAX as u32) as i32]))
                .collect();
            m.insert("foyers".into(), Tag::List(liste));
            Ok(m)
        },
        decode: |m| {
            let mut c = FoyersSuivis::default();
            let version = lire_i64(m, "v", 0);
            if version > 1 {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            if version != 1 {
                return Ok(c);
            }
            if let Some(Tag::List(l)) = m.get(&"foyers".into()) {
                for t in l.iter().take(crate::domaine::chauffage::MAX_FOYERS) {
                    if let Tag::IntArray(v) = t
                        && v.len() == 4
                    {
                        c.foyers.push(([v[0], v[1], v[2]], v[3].max(0) as u32));
                    }
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// Les blocs de réserve d'un niveau (lot E) : tonneaux, séchoirs, râteliers et litières, et ce
/// qu'ils contiennent. Chaque entrée : position et `reserves::Nombres`.
///
/// Rien ne se perd à la relecture (revue F10) : une entrée illisible (format ancien, au-delà du
/// plafond) est gardée telle quelle dans `illisibles` et réécrite ; une table d'une version plus
/// récente du mod est gardée entière dans `inconnu`, et le mod ne touche alors à rien.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReservesSuivies {
    pub blocs: Vec<([i32; 3], crate::domaine::reserves::Nombres)>,
    pub illisibles: Vec<Tag>,
    pub inconnu: Option<Compound>,
}

/// Entrées relues au plus par niveau ; les suivantes restent illisibles, gardées.
pub const MAX_RESERVES_LUES: usize = 16_384;

fn reserve_lue(t: &Tag, version: i64) -> Option<([i32; 3], crate::domaine::reserves::Nombres)> {
    let Tag::IntArray(v) = t else { return None };
    if v.len() != 9 {
        return None;
    }
    let octet = |x: i32| u8::try_from(x).ok();
    let d = ((v[6] as i64) << 32) | (v[7] as u32 as i64);
    let f = f32::from_bits(v[8] as u32);
    let nombres = (octet(v[3])?, octet(v[4])?, octet(v[5])?, d, f);
    use crate::domaine::reserves::Reserve;
    // Version 2 : le lait et la viande crue n'ont pas de date ; relus, ils en reçoivent une
    // inconnue, réécrite en version 3 (revue de la passe 5).
    let r = if version == 2 { Reserve::depuis_nombres_v2(nombres)? } else { Reserve::depuis_nombres(nombres)? };
    Some(([v[0], v[1], v[2]], r.vers_nombres()))
}

pub static RESERVES: AttachmentType<ReservesSuivies> = AttachmentType {
    namespace: MOD_ID,
    name: "reserves",
    default: ReservesSuivies::default,
    codec: Some(AttachmentCodec {
        encode: |c| {
            if let Some(m) = &c.inconnu {
                return Ok(m.clone());
            }
            let mut m = Compound::new();
            ecrire_i64(&mut m, "v", crate::domaine::reserves::VERSION_RESERVES);
            let liste: Vec<Tag> = c
                .blocs
                .iter()
                .map(|(p, (sorte, a, b, d, f))| {
                    Tag::IntArray(vec![
                        p[0],
                        p[1],
                        p[2],
                        *sorte as i32,
                        *a as i32,
                        *b as i32,
                        (*d >> 32) as i32,
                        *d as i32,
                        f.to_bits() as i32,
                    ])
                })
                .collect();
            m.insert("blocs".into(), Tag::List(liste));
            if !c.illisibles.is_empty() {
                m.insert("illisibles".into(), Tag::List(c.illisibles.clone()));
            }
            Ok(m)
        },
        decode: |m| {
            let mut c = ReservesSuivies::default();
            let version = lire_i64(m, "v", 0);
            if version > crate::domaine::reserves::VERSION_RESERVES {
                c.inconnu = Some(m.clone());
                return Ok(c);
            }
            if let Some(Tag::List(l)) = m.get(&"illisibles".into()) {
                c.illisibles.extend(l.iter().cloned());
            }
            if let Some(Tag::List(l)) = m.get(&"blocs".into()) {
                for t in l.iter() {
                    // Le format 1 (lot E avant revue) ne gardait ni la source ni l'âge : gardé tel quel.
                    let lisible = version == 2 || version == crate::domaine::reserves::VERSION_RESERVES;
                    match reserve_lue(t, version).filter(|_| lisible) {
                        Some(r) if c.blocs.len() < MAX_RESERVES_LUES => c.blocs.push(r),
                        _ => c.illisibles.push(t.clone()),
                    }
                }
            }
            Ok(c)
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- eau de mer (par chunk)

/// Version de la règle de conversion des océans : un chunk marqué d'une version plus ancienne se
/// convertit de nouveau (`jeu::mer`).
pub const VERSION_MER: i64 = 1;

/// Le chunk a vu l'eau de ses océans changée en eau de mer, selon la règle de cette version (0 :
/// jamais). La marque reste : une eau douce posée plus tard par un joueur reste douce.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MerConvertie {
    pub version: i64,
}

pub static MER: AttachmentType<MerConvertie> = AttachmentType {
    namespace: MOD_ID,
    name: "mer",
    default: MerConvertie::default,
    codec: Some(AttachmentCodec {
        encode: |m| {
            let mut c = Compound::new();
            ecrire_i64(&mut c, "v", 1);
            ecrire_i64(&mut c, "conversion", m.version);
            Ok(c)
        },
        decode: |c| {
            // Un format plus récent que celui du mod repart de zéro : la conversion se refait, et
            // ne change que l'eau douce restée sous le niveau de la mer.
            if lire_i64(c, "v", 0) > 1 {
                return Ok(MerConvertie::default());
            }
            Ok(MerConvertie {
                version: lire_i64(c, "conversion", 0).clamp(0, VERSION_MER),
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

// ---------------------------------------------------------------- vent qui pousse (par joueur)

/// Le vent chez le joueur (lot « vent ») : calculé chaque seconde par le serveur (`jeu::vent`),
/// copié au client, qui pousse le joueur. Une pièce à part de `JOUEUR` : le vent se coupe et se
/// relit sans toucher à l'état du corps.
pub static VENT: AttachmentType<crate::domaine::vent::VentJoueur> = AttachmentType {
    namespace: MOD_ID,
    name: "vent",
    default: crate::domaine::vent::VentJoueur::default,
    codec: Some(AttachmentCodec {
        encode: |v| {
            let mut c = Compound::new();
            ecrire_i64(&mut c, "v", 1);
            ecrire_f32(&mut c, "force", v.force);
            ecrire_f32(&mut c, "kmh", v.kmh);
            ecrire_f32(&mut c, "cap", v.cap);
            ecrire_i64(&mut c, "abri", v.abri as i64);
            ecrire_i64(&mut c, "graine", v.graine as i64);
            ecrire_i64(&mut c, "en_selle", v.en_selle as i64);
            ecrire_f32(&mut c, "filet", v.filet);
            Ok(c)
        },
        decode: |c| {
            // Un format plus récent, ou une valeur hors bornes : pas de vent plutôt qu'un vent inventé.
            if lire_i64(c, "v", 0) > 1 {
                return Ok(crate::domaine::vent::VentJoueur::default());
            }
            Ok(crate::domaine::vent::VentJoueur {
                force: lire_borne(c, "force", 0.0, 0.0, crate::domaine::vent::FORCE_MAX),
                kmh: lire_borne(c, "kmh", 0.0, 0.0, crate::domaine::vent::TEMPETE_MAX_KMH),
                cap: lire_f32(c, "cap", 0.0).rem_euclid(360.0),
                abri: lire_i64(c, "abri", 0) != 0,
                graine: lire_i64(c, "graine", 0) as u32,
                en_selle: lire_i64(c, "en_selle", 0) != 0,
                filet: lire_borne(c, "filet", 0.0, 0.0, 1.0),
            })
        },
    }),
    copy_on_death: false,
    sync: true,
};

// ---------------------------------------------------------------- température du conteneur ouvert

/// La température du conteneur que le joueur vient d'ouvrir (règles du froid, 17/12/2026) : posée
/// par le serveur à l'ouverture, ôtée à la fermeture, copiée au client qui l'écrit dans le titre
/// (`fraicheur::titre_du_conteneur`). Une valeur illisible ou d'un format plus récent : rien.
pub static CONTENEUR: AttachmentType<Option<f32>> = AttachmentType {
    namespace: MOD_ID,
    name: "conteneur",
    default: || None,
    codec: Some(AttachmentCodec {
        encode: |t| {
            let mut c = Compound::new();
            ecrire_i64(&mut c, "v", 1);
            if let Some(t) = t.filter(|t| t.is_finite()) {
                ecrire_f32(&mut c, "t", t);
            }
            Ok(c)
        },
        decode: |c| {
            if lire_i64(c, "v", 0) > 1 {
                return Ok(None);
            }
            let t = lire_f32(c, "t", f32::NAN);
            Ok(t.is_finite().then_some(t.clamp(-100.0, 100.0)))
        },
    }),
    copy_on_death: false,
    sync: true,
};

// ---------------------------------------------------------------- musique d'ambiance (par joueur)

/// Drapeaux météo/lieu synchronisés pour la musique d'ambiance (`ActiviteMusique::drapeaux`).
pub const MUSIQUE_NEIGE: u8 = 1;
pub const MUSIQUE_ORAGE: u8 = 2;
pub const MUSIQUE_CIEL: u8 = 4;
pub const MUSIQUE_FEU_CAMP: u8 = 8;
const MUSIQUE_DRAPEAUX: u8 = MUSIQUE_NEIGE | MUSIQUE_ORAGE | MUSIQUE_CIEL | MUSIQUE_FEU_CAMP;

/// Signaux musicaux détectés par le serveur et synchronisés au client (`jeu::musique`).
/// Une pièce à part de `JOUEUR` : légère, sans toucher à l'état du corps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiviteMusique {
    /// Identifiant de session serveur : tout changement resynchronise le client sans faux signal.
    pub generation: u32,
    /// Incrémenté à chaque événement de combat (coup reçu/donné ou monstre hostile à portée).
    pub combat_seq: u32,
    /// Incrémenté à chaque geste de jardinage (houe, semis, récolte).
    pub jardinage_seq: u32,
    /// Incrémenté à chaque bûche coupée.
    pub bucheronnage_seq: u32,
    /// Drapeaux `MUSIQUE_*` (neige, orage, ciel visible, feu de camp allumé proche).
    pub drapeaux: u8,
}

pub static MUSIQUE: AttachmentType<ActiviteMusique> = AttachmentType {
    namespace: MOD_ID,
    name: "musique",
    default: ActiviteMusique::default,
    codec: Some(AttachmentCodec {
        encode: |m| {
            let mut c = Compound::new();
            ecrire_i64(&mut c, "v", 1);
            ecrire_i64(&mut c, "gen", i64::from(m.generation));
            ecrire_i64(&mut c, "combat", i64::from(m.combat_seq));
            ecrire_i64(&mut c, "jardinage", i64::from(m.jardinage_seq));
            ecrire_i64(&mut c, "bucheronnage", i64::from(m.bucheronnage_seq));
            c.insert("drapeaux".into(), Tag::Byte((m.drapeaux & MUSIQUE_DRAPEAUX) as i8));
            Ok(c)
        },
        decode: |c| {
            if lire_i64(c, "v", 0) > 1 {
                return Ok(ActiviteMusique::default());
            }
            let drapeaux = match c.get(&"drapeaux".into()) {
                Some(Tag::Byte(b)) => (*b as u8) & MUSIQUE_DRAPEAUX,
                _ => 0,
            };
            Ok(ActiviteMusique {
                generation: lire_i64(c, "gen", 0).clamp(0, i64::from(u32::MAX)) as u32,
                combat_seq: lire_i64(c, "combat", 0).clamp(0, i64::from(u32::MAX)) as u32,
                jardinage_seq: lire_i64(c, "jardinage", 0).clamp(0, i64::from(u32::MAX)) as u32,
                bucheronnage_seq: lire_i64(c, "bucheronnage", 0).clamp(0, i64::from(u32::MAX)) as u32,
                drapeaux,
            })
        },
    }),
    copy_on_death: false,
    sync: true,
};

// ---------------------------------------------------------------- état partagé en mémoire

/// Ce que le serveur sait du monde à cet instant, pour les hooks qui ne lisent pas le temps.
#[derive(Clone, Copy, Debug)]
pub struct ContexteMonde {
    pub game_time: i64,
    pub day_time: i64,
    pub decalage_jours: i64,
    pub graine: u64,
    pub meteo: MeteoJour,
    pub meteo_demain: MeteoJour,
    /// Jour (avec décalage) de la météo calculée.
    pub jour_meteo: i64,
    pub pret: bool,
    /// Décalage fixé par `/survie saison fixer`, à écrire sur l'Overworld au prochain tick du niveau
    /// principal : la commande peut venir du Nether ou de l'End (G-F4).
    pub decalage_en_attente: Option<i64>,
    /// Jour où le stress des bêtes s'est allumé dans ce monde (A2 du lot E) ; `None` : pas encore lu.
    pub elevage_depuis: Option<i64>,
    /// Le ciel du jour du calendrier `jour_du_ciel`, figé du lever au lever (D4 du lot « jour ») :
    /// `serveur::tick_niveau` le recalcule au lever (ou quand le calendrier saute), avec les
    /// réglages de ce moment, gardés dans `reglage_ciel`.
    pub ciel: crate::domaine::jour::CielDuJour,
    pub reglage_ciel: crate::domaine::jour::ReglageJour,
    pub jour_du_ciel: i64,
}

impl Default for ContexteMonde {
    fn default() -> Self {
        ContexteMonde {
            game_time: 0,
            day_time: 0,
            decalage_jours: 0,
            graine: 0,
            meteo: MeteoJour::default(),
            meteo_demain: MeteoJour::default(),
            jour_meteo: i64::MIN,
            pret: false,
            decalage_en_attente: None,
            elevage_depuis: None,
            ciel: crate::domaine::jour::CielDuJour::DU_JEU,
            reglage_ciel: crate::domaine::jour::ReglageJour::DU_JEU,
            jour_du_ciel: i64::MIN,
        }
    }
}

impl ContexteMonde {
    /// Jour du calendrier (jour du monde + décalage).
    pub fn jour(&self) -> i64 {
        self.jour_a(self.day_time)
    }

    /// Jour du calendrier qui contient `day_time`.
    pub fn jour_a(&self, day_time: i64) -> i64 {
        crate::domaine::jour::jour_de(day_time)
            .saturating_add(self.decalage_jours)
            .clamp(-MAX_JOURS, MAX_JOURS)
    }

    pub fn fraction_jour(&self) -> f32 {
        self.day_time.rem_euclid(24_000) as f32 / 24_000.0
    }

    /// Tient le ciel du jour : recalculé seulement quand le jour du calendrier change (au lever, où
    /// l'horloge avance à 1, ou par un saut du calendrier), avec les réglages du moment (D4).
    pub fn caler_ciel(&mut self, r: &Reglages) {
        let jour = self.jour();
        if jour != self.jour_du_ciel {
            self.reglage_ciel = crate::domaine::jour::ReglageJour::de(r);
            self.ciel = crate::domaine::jour::CielDuJour::du_jour(jour, &self.reglage_ciel);
            self.jour_du_ciel = jour;
        }
    }

    /// Le ciel du jour du calendrier (`domaine::jour`) : lever, coucher, vitesse de l'horloge.
    pub fn ciel_du_jour(&self) -> crate::domaine::jour::CielDuJour {
        self.ciel_a(self.day_time)
    }

    /// Le ciel du jour qui contient `day_time` : celui du jour, figé, ou celui d'un autre jour avec
    /// les mêmes réglages.
    pub fn ciel_a(&self, day_time: i64) -> crate::domaine::jour::CielDuJour {
        let jour = self.jour_a(day_time);
        if jour == self.jour_du_ciel {
            self.ciel
        } else {
            crate::domaine::jour::CielDuJour::du_jour(jour, &self.reglage_ciel)
        }
    }

    /// Tics réels (`jour::tics_reels`) à `day_time`, sans le décalage du calendrier : pour mesurer
    /// le temps réel entre deux heures du jeu (nuit dormie).
    pub fn tics_reels(&self, day_time: i64) -> i64 {
        crate::domaine::jour::tics_reels(day_time, &self.ciel_a(day_time))
    }
}

/// Climat d'une colonne de chunk, relevé autour des joueurs, pour les hooks de cultures qui ne
/// lisent pas le biome.
#[derive(Clone, Debug)]
pub struct ClimatChunk {
    pub biome: String,
    pub t_vanilla: f32,
    pub humidite: f32,
    /// La famille de climat de la colonne (`climat::famille_du_lieu` : une rivière ou une plage a
    /// celle des terres voisines).
    pub famille: Famille,
    /// Climat moyen lissé sur les biomes voisins (moyenne, saisons, écart du jour).
    pub profil: crate::domaine::climat::Profil,
}

/// Ce que le client a lu au dernier tick, pour les hooks de dessin qui n'ont pas d'hôte mutable.
#[derive(Clone, Debug)]
pub struct VueClient {
    pub etat: EtatJoueur,
    pub famille: Famille,
    pub sous_terre: bool,
    pub y: f64,
    pub pret: bool,
}

impl Default for VueClient {
    fn default() -> Self {
        VueClient {
            etat: EtatJoueur::default(),
            famille: Famille::Temperee,
            sous_terre: false,
            y: 64.0,
            pret: false,
        }
    }
}

/// Par joueur, côté serveur : ce qui sert entre deux calculs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memoire {
    /// Valeur de givre à maintenir chaque tick.
    pub givre: i32,
    /// Sprint interdit (soif, chaleur).
    pub sprint_interdit: bool,
    /// Le joueur a cassé un bloc depuis le dernier calcul.
    pub minage: bool,
    /// Dernière pièce fermée trouvée (recherche toutes les 5 s).
    pub abri: Option<crate::domaine::abri::Abri>,
    /// Somme des sources proches et feu à moins de 3 blocs, à la dernière recherche.
    pub sources: f32,
    pub feu_proche: bool,
    /// La recherche a déjà été faite au moins une fois.
    pub cherche: bool,
    /// Dernier avertissement montré dans la barre d'action (0 : aucun), pour ne le dire qu'au changement.
    pub avertissement: u8,
    /// Dernier stade de la maladie annoncé au joueur (`Stade as u8`), pour dire chaque changement une fois.
    pub stade_dit: u8,
    /// Le ressenti poste par poste, au dernier calcul, pour `/survie`.
    pub ressenti: crate::domaine::climat::DetailRessenti,
}

/// Un verrou, même empoisonné par une panique ailleurs : la donnée reste utilisable et le poison
/// est levé, au lieu d'éteindre la fonction sans bruit jusqu'au redémarrage (G-C6).
pub fn verrou<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| {
        m.clear_poison();
        e.into_inner()
    })
}

/// Section verticale d'une clé de cache : les biomes sont en 3D (grottes luxuriantes sous une
/// plaine), une grotte et la surface n'ont pas le même climat (G-F8). 32 blocs par section.
pub fn section(y: i32) -> i32 {
    y >> 5
}

pub struct Partage {
    pub reglages: RwLock<Arc<Reglages>>,
    pub monde: Mutex<ContexteMonde>,
    pub climats: Mutex<HashMap<(String, i32, i32, i32), ClimatChunk>>,
    pub client: Mutex<VueClient>,
    pub memoire: Mutex<HashMap<u128, Memoire>>,
}

pub static PARTAGE: LazyLock<Partage> = LazyLock::new(|| Partage {
    reglages: RwLock::new(Arc::new(Reglages::default())),
    monde: Mutex::new(ContexteMonde::default()),
    climats: Mutex::new(HashMap::new()),
    client: Mutex::new(VueClient::default()),
    memoire: Mutex::new(HashMap::new()),
});

/// Réglages partagés : une copie du pointeur, jamais un verrou gardé pendant un appel au jeu.
pub fn reglages() -> Arc<Reglages> {
    let g = PARTAGE.reglages.read().unwrap_or_else(|e| {
        PARTAGE.reglages.clear_poison();
        e.into_inner()
    });
    Arc::clone(&g)
}

/// Un monde se ferme (serveur arrêté) : ce qui en venait part, pour que le monde suivant ouvert dans
/// le même processus (solo) ne reprenne ni ses biomes, ni sa météo, ni ses joueurs (G-F3).
pub fn oublier_le_monde() {
    *verrou(&PARTAGE.monde) = ContexteMonde::default();
    verrou(&PARTAGE.climats).clear();
    verrou(&PARTAGE.memoire).clear();
    GAME_TIME.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Le client quitte un monde ou un serveur : sa vue repart de zéro au suivant (G-F3).
pub fn oublier_la_vue_client() {
    *verrou(&PARTAGE.client) = VueClient::default();
}

/// Réglages rechargés : les climats retenus (calculés avec les anciens réglages) et la météo du jour
/// sont recalculés (G-F3).
pub fn reglages_changes() {
    verrou(&PARTAGE.climats).clear();
    verrou(&PARTAGE.monde).jour_meteo = i64::MIN;
}

/// Temps du monde, lisible sans verrou par les hooks appelés très souvent (bêtes, cultures).
pub static GAME_TIME: AtomicI64 = AtomicI64::new(0);

pub fn game_time() -> i64 {
    GAME_TIME.load(Ordering::Relaxed)
}

/// Oublie un joueur déconnecté.
pub fn oublier(uuid: u128) {
    {
        let mut m = verrou(&PARTAGE.memoire);
        m.remove(&uuid);
    }
}

pub fn monde() -> ContexteMonde {
    *verrou(&PARTAGE.monde)
}

/// Les tics du calendrier, la base des saisons, de la fraîcheur et des réserves : jours entiers du
/// monde et décalage du calendrier, plus le temps **réel** écoulé depuis le lever
/// (`jour::tics_reels`) : avec le jour des saisons, l'horloge du jeu avance plus ou moins vite, et
/// une nuit d'hiver dormie compte ses 15 h (A6 du lot E, lot « jour »). `None` tant que le monde n'a
/// pas été lu (S10) : rien ne vieillit.
pub fn calendrier() -> Option<i64> {
    let m = monde();
    m.pret.then(|| {
        m.tics_reels(m.day_time)
            .saturating_add(m.decalage_jours.clamp(-MAX_JOURS, MAX_JOURS).saturating_mul(24_000))
    })
}

pub fn vue_client() -> VueClient {
    verrou(&PARTAGE.client).clone()
}

pub fn memoire(uuid: u128) -> Memoire {
    verrou(&PARTAGE.memoire)
        .get(&uuid)
        .copied()
        .unwrap_or_default()
}

pub fn modifier_memoire(uuid: u128, f: impl FnOnce(&mut Memoire)) {
    {
        let mut m = verrou(&PARTAGE.memoire);
        f(m.entry(uuid).or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_etat_du_joueur_fait_l_aller_retour() {
        let mut e = EtatJoueur {
            t_corps: 35.2,
            ciel: 2,
            famille: 3,
            sous_terre: true,
            conseil_pioche: true,
            neige_sol: 64,
            neige_dessinee: true,
            conseil_neige: true,
            ..EtatJoueur::default()
        };
        e.soif.niveau = 7.5;
        e.nutrition.derniers = vec!["minecraft:bread".into()];
        let c = encoder_joueur(&e).unwrap();
        let d = decoder_joueur(&c).unwrap();
        assert_eq!(d.t_corps, 35.2);
        assert_eq!((d.famille, d.sous_terre), (3, true), "la famille et « sous terre » vont au client (G-F1)");
        assert_eq!(d.neige_sol, 64, "la neige au sol va au client (lot « sol »)");
        let mut abime = c.clone();
        abime.insert("neige_sol".into(), Tag::Byte(-1));
        assert_eq!(decoder_joueur(&abime).unwrap().neige_sol, 100, "une part hors bornes est ramenée à 100");
        assert_eq!(d.soif.niveau, 7.5);
        assert_eq!(d.nutrition.derniers, vec!["minecraft:bread".to_string()]);
        assert_eq!(d.ciel, 2);
        assert!(d.t_interieur.is_nan());
        assert!(d.conseil_pioche, "le conseil de la pioche ne se redit pas");
        assert!(!decoder_joueur(&Compound::new()).unwrap().conseil_pioche);
        let mut mort = d.clone();
        mort.reapparition();
        assert!(mort.conseil_pioche, "la mort ne fait pas redire le conseil");
        assert!(d.neige_dessinee, "la neige dessinée va au client (C1)");
        assert!(mort.conseil_neige, "ni celui de la neige (E7)");
        assert!(!decoder_joueur(&Compound::new()).unwrap().conseil_neige);
    }

    #[test]
    fn l_octet_des_tropiques_garde_le_conseil_et_fait_l_aller_retour() {
        let code = code_tropiques(0, true, true, false);
        assert_eq!(code, TROPIQUES_ACTIFS | TROPIQUES_MOUSSON | SAISONS_DU_SERVEUR);
        // Hors des tropiques, seul le conseil déjà donné reste, avec les saisons du serveur (S6).
        assert_eq!(
            code_tropiques(code | TROPIQUES_CONSEIL, false, true, false),
            TROPIQUES_CONSEIL | SAISONS_DU_SERVEUR
        );
        // Sans saisons, pas de mousson ni de couleurs des saisons.
        assert_eq!(code_tropiques(0, true, false, false), TROPIQUES_ACTIFS);
        // Une rivière du désert ou de la savane : la pluie du jeu masquée.
        assert_eq!(
            code_tropiques(TROPIQUES_CONSEIL, false, true, true),
            PLUIE_MASQUEE | TROPIQUES_CONSEIL | SAISONS_DU_SERVEUR
        );
        // L'ancien bit des gouttes de la savane (4) s'efface à la lecture.
        let mut ancien = encoder_joueur(&EtatJoueur { tropiques: 4 | TROPIQUES_ACTIFS, ..EtatJoueur::default() }).unwrap();
        ancien.insert("tropiques".into(), Tag::Byte(4 | TROPIQUES_ACTIFS as i8));
        assert_eq!(decoder_joueur(&ancien).unwrap().tropiques, TROPIQUES_ACTIFS);
        let e = EtatJoueur { tropiques: code | TROPIQUES_CONSEIL, ..EtatJoueur::default() };
        let c = encoder_joueur(&e).unwrap();
        assert_eq!(decoder_joueur(&c).unwrap().tropiques, e.tropiques);
        let mut abime = c.clone();
        abime.insert("tropiques".into(), Tag::Byte(-1));
        assert_eq!(decoder_joueur(&abime).unwrap().tropiques, TROPIQUES_BITS, "bits inconnus effacés");
        let mut mort = e.clone();
        mort.reapparition();
        assert_eq!(mort.tropiques, e.tropiques, "la mort ne fait pas redire le conseil");
        assert_eq!(decoder_joueur(&Compound::new()).unwrap().tropiques, 0);
    }

    #[test]
    fn une_sauvegarde_retouchee_reste_dans_les_bornes() {
        let mut c = Compound::new();
        c.insert("soif".into(), Tag::Double(f64::NAN.to_bits()));
        c.insert("t_corps".into(), Tag::Double(f64::INFINITY.to_bits()));
        ecrire_f32(&mut c, "chaleur_interne", 1.0e30);
        ecrire_i64(&mut c, "jour", i64::MAX);
        c.insert("t_interieur".into(), Tag::Float(f32::INFINITY.to_bits()));
        let d = decoder_joueur(&c).unwrap();
        assert_eq!(d.soif.niveau, 20.0);
        assert_eq!(d.t_corps, 37.0);
        assert_eq!(d.chaleur_interne, 5.0);
        assert_eq!(d.jour, MAX_JOURS);
        assert!(d.t_interieur.is_nan());
        let cal = (CALENDRIER.codec.as_ref().unwrap().decode)(&{
            let mut m = Compound::new();
            ecrire_i64(&mut m, "decalage", i64::MAX);
            m
        })
        .unwrap();
        let monde = ContexteMonde {
            day_time: i64::MAX,
            decalage_jours: cal.decalage_jours,
            ..ContexteMonde::default()
        };
        assert_eq!(monde.jour(), MAX_JOURS);
    }

    #[test]
    fn un_format_futur_redonne_le_defaut() {
        let mut c = Compound::new();
        ecrire_i64(&mut c, "v", 99);
        ecrire_f32(&mut c, "t_corps", 30.0);
        assert_eq!(decoder_joueur(&c).unwrap().t_corps, 37.0);
    }

    #[test]
    fn la_reapparition_garde_l_acclimatation() {
        let mut e = EtatJoueur {
            t_corps: 30.0,
            acclimatation: -0.6,
            ..EtatJoueur::default()
        };
        e.soif.niveau = 1.0;
        e.reapparition();
        assert_eq!(e.t_corps, 37.0);
        assert_eq!(e.soif.niveau, 20.0);
        assert_eq!(e.acclimatation, -0.6);
    }

    #[test]
    fn la_maladie_se_garde_et_l_ancienne_contamination_se_reprend() {
        let e = EtatJoueur {
            maladie: Maladie {
                gravite: 42.0,
                incubation: 0.0,
                calme: 30.0,
                apaise: 5.0,
                minute: 12.0,
                avarie: true,
            },
            jour_soin_lit: 7,
            ..EtatJoueur::default()
        };
        let relu = decoder_joueur(&encoder_joueur(&e).unwrap()).unwrap();
        assert_eq!(relu.maladie, e.maladie);
        assert_eq!(relu.jour_soin_lit, 7);
        // Ancien format : des secondes de « contamination ». Malade, il le reste au premier stade.
        let mut ancien = Compound::new();
        ecrire_f32(&mut ancien, "contamination", 120.0);
        let m = decoder_joueur(&ancien).unwrap().maladie;
        assert_eq!(m.gravite, 10.0);
        // Valeurs hors bornes ou non finies : ramenées dans les bornes.
        let mut faux = Compound::new();
        ecrire_f32(&mut faux, "gravite", 1e9);
        ecrire_f32(&mut faux, "incubation", f32::NAN);
        ecrire_f32(&mut faux, "calme", -5.0);
        let m = decoder_joueur(&faux).unwrap().maladie;
        assert!(m.gravite == 100.0 && m.incubation == 0.0 && m.calme == 0.0);
    }

    #[test]
    fn la_reapparition_garde_le_calendrier_et_la_meteo() {
        let mut e = EtatJoueur { jour: 40, ciel: 2, vent: 30.0, vague: -5.0, famille: 1, t_corps: 33.0, ..EtatJoueur::default() };
        e.reapparition();
        assert_eq!((e.jour, e.ciel, e.vent, e.vague, e.famille), (40, 2, 30.0, -5.0, 1), "G-F15");
        assert_eq!(e.t_corps, 37.0);
    }

    #[test]
    fn un_codec_plus_recent_repart_du_defaut() {
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 3);
        ecrire_f32(&mut m, "stress", 80.0);
        ecrire_i64(&mut m, "decalage", 30);
        assert_eq!((BETE.codec.as_ref().unwrap().decode)(&m).unwrap(), (BETE.default)(), "G-F15");
        assert_eq!((CALENDRIER.codec.as_ref().unwrap().decode)(&m).unwrap().decalage_jours, 0);
        assert!((CULTURES.codec.as_ref().unwrap().decode)(&m).unwrap().depuis.is_empty());
    }

    #[test]
    fn une_bete_de_la_version_1_se_relit_et_la_2_fait_l_aller_retour() {
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 1);
        ecrire_f32(&mut m, "stress", 40.0);
        let b = (BETE.codec.as_ref().unwrap().decode)(&m).unwrap();
        assert_eq!((b.stress, b.nourrie_jusqua, b.dit_jour), (40.0, 0, i64::MIN));
        let b = EtatBete { stress: 12.0, dernier: 5, degats: 1.0, nourrie_jusqua: 48_000, causes: 5, dit_jour: 3 };
        let c = BETE.codec.as_ref().unwrap();
        assert_eq!((c.decode)(&(c.encode)(&b).unwrap()).unwrap(), b);
    }

    #[test]
    fn les_reserves_ne_perdent_rien_a_la_relecture() {
        let c = RESERVES.codec.as_ref().unwrap();
        // Une version plus récente est gardée entière.
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 99);
        ecrire_i64(&mut m, "x", 7);
        let r = (c.decode)(&m).unwrap();
        assert_eq!((c.encode)(&r).unwrap(), m);
        // Le format 1 et une entrée cassée sont gardés tels quels, une entrée du format 2 est lue.
        let ancienne = Tag::IntArray(vec![0, 64, 0, 1, 2, 0, 0, 0, 0]);
        let cassee = Tag::IntArray(vec![1, 2]);
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 1);
        m.insert("blocs".into(), Tag::List(vec![ancienne.clone()]));
        let r = (c.decode)(&m).unwrap();
        assert_eq!((r.blocs.len(), r.illisibles.len()), (0, 1));
        let r2 = ReservesSuivies { blocs: vec![([1, 2, 3], (7, 0, 0, 0, 0.0))], illisibles: vec![ancienne, cassee], inconnu: None };
        let relu = (c.decode)(&(c.encode)(&r2).unwrap()).unwrap();
        assert_eq!(relu, r2);

        // Une table de version 2 : le lait (sorte 1) n'avait pas de date, il en reçoit une inconnue ;
        // le fromage (sorte 2) garde la sienne. Réécrite en version 3, la date inconnue fait
        // l'aller-retour (revue de la passe 5).
        use crate::domaine::reserves::{DEPUIS_INCONNU, VERSION_RESERVES};
        let lait = Tag::IntArray(vec![1, 2, 3, 1, 2, 0, 0, 0, 0.5f32.to_bits() as i32]);
        let fromage = Tag::IntArray(vec![4, 5, 6, 2, 2, 0, 0, 900, 0]);
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 2);
        m.insert("blocs".into(), Tag::List(vec![lait, fromage]));
        let r = (c.decode)(&m).unwrap();
        assert_eq!(r.blocs, vec![([1, 2, 3], (1, 2, 0, DEPUIS_INCONNU, 0.5)), ([4, 5, 6], (2, 2, 0, 900, 0.0))]);
        let ecrit = (c.encode)(&r).unwrap();
        assert_eq!(lire_i64(&ecrit, "v", 0), VERSION_RESERVES);
        assert_eq!((c.decode)(&ecrit).unwrap(), r);
    }

    #[test]
    fn le_sol_d_un_chunk_survit_a_la_fermeture_et_reste_borne() {
        let codec = SOL.codec.as_ref().unwrap();
        let mut c = SolDuChunk::default();
        c.vu[3] = 48_000;
        c.jour_vu[3] = 78;
        c.adoptee = 0b1000_0000_0000_1000;
        c.adoptee_sous_branches = 0b0100;
        c.neige[3] = 0b1010;
        c.neige_sous_feuillus[5] = 0b0110;
        c.litiere[15] = u16::MAX;
        c.nettoye[0] = 1;
        c.nettoye_jusqu_a = 168;
        c.neige_depuis = 47_000;
        assert_eq!((codec.decode)(&(codec.encode)(&c).unwrap()).unwrap(), c);
        // Rien de gardé : rien de vu, rien de posé.
        let vide = (codec.decode)(&Compound::new()).unwrap();
        assert_eq!(vide, SolDuChunk::default());
        // Une sauvegarde retouchée : masques ramenés à 16 bits, tableaux de mauvaise taille ignorés.
        let mut m = (codec.encode)(&c).unwrap();
        m.insert("neige".into(), Tag::LongArray(vec![-1; 16]));
        m.insert("vu".into(), Tag::LongArray(vec![5; 3]));
        let r = (codec.decode)(&m).unwrap();
        assert_eq!(r.neige, [0; 16]);
        assert_eq!(r.vu, [JAMAIS; 16]);
        assert_eq!(r.litiere[15], u16::MAX);
        assert_eq!(r.jour_vu[3], 78);
        // Une sauvegarde d'avant les dates du calendrier : jamais vue au calendrier.
        let mut ancien = (codec.encode)(&c).unwrap();
        ancien.remove(&"jour_vu".into());
        ancien.remove(&"adoptee".into());
        ancien.remove(&"adoptee_sous_branches".into());
        ancien.remove(&"neige_sous_feuillus".into());
        let relu = (codec.decode)(&ancien).unwrap();
        assert_eq!(relu.neige_sous_feuillus, [0; 16], "pas de neige sous les cimes avant la revue E2");
        assert_eq!(relu.neige[3], 0b1010);
        assert_eq!(relu.jour_vu, [JAMAIS; 16]);
        assert_eq!(relu.adoptee, 0, "un chunk d'avant l'adoption adopte sa litière une fois");
        assert_eq!(relu.adoptee_sous_branches, 0, "et celle de sous les branches, une fois aussi");
    }

    /// Revue « frigo » : une glace entamée d'une sauvegarde d'avant garde sa part fondue, quelle que
    /// soit sa sorte ; l'eau qui gèle et une réserve inconnue ne bougent pas.
    #[test]
    fn une_glace_entamee_d_avant_le_frigo_garde_sa_part_fondue() {
        use crate::domaine::thermique::RESERVE_GLACE;
        let codec = GLACE.codec.as_ref().unwrap();
        let mut v3 = Compound::new();
        ecrire_i64(&mut v3, "v", 3);
        v3.insert(
            "absorbe".into(),
            Tag::List(vec![
                Tag::LongArray(vec![0, 64, 0, 25_000_000, 50_000_000, 10]),
                Tag::LongArray(vec![1, 64, 0, 150_000_000, 200_000_000, 10]),
                Tag::LongArray(vec![2, 64, 0, 80_000_000, 800_000_000, 10]),
                Tag::LongArray(vec![3, 64, 0, 1_000_000, -6_250_000, 10]),
                Tag::LongArray(vec![4, 64, 0, 7, 123, 10]),
            ]),
        );
        let lu = (codec.decode)(&v3).unwrap();
        for (x, part, facteur) in [(0, 0.5, 1.0), (1, 0.75, 4.0), (2, 0.1, 16.0)] {
            let (total, reserve, _) = lu.absorbe[&[x, 64, 0]];
            assert_eq!(reserve, (RESERVE_GLACE * facteur).round() as i64);
            assert!(
                (total as f64 / reserve as f64 - part).abs() < 1e-6,
                "glace {x} : {total} / {reserve}"
            );
        }
        assert_eq!(lu.absorbe[&[3, 64, 0]], (1_000_000, -6_250_000, 10));
        assert_eq!(lu.absorbe[&[4, 64, 0]], (7, 123, 10));
        // Relue après écriture (version 4), elle n'est pas convertie une seconde fois.
        let relu = (codec.decode)(&(codec.encode)(&lu).unwrap()).unwrap();
        assert_eq!(relu, lu);
    }

    #[test]
    fn la_glace_entamee_survit_a_la_fermeture() {
        let mut g = GlaceEntamee::default();
        g.absorbe
            .insert([3, 64, -7], (28_750_000, 115_000_000, 48_000));
        g.absorbe
            .insert([4, 63, -7], (1_000_000, -6_250_000, 48_020));
        let codec = GLACE.codec.as_ref().unwrap();
        let m = (codec.encode)(&g).unwrap();
        assert_eq!((codec.decode)(&m).unwrap(), g);
        // Une sauvegarde de la version 2 (sans date) se relit, datée du tic zéro.
        let mut v2 = Compound::new();
        ecrire_i64(&mut v2, "v", 2);
        v2.insert(
            "absorbe".into(),
            Tag::List(vec![Tag::LongArray(vec![3, 64, -7, 12_500_000, 50_000_000])]),
        );
        // Ses réserves d'avant la revue « frigo » sont converties : un quart fondu le reste.
        assert_eq!(
            (codec.decode)(&v2).unwrap().absorbe.get(&[3, 64, -7]),
            Some(&(28_750_000, 115_000_000, 0))
        );
        let mut plus_recent = Compound::new();
        ecrire_i64(&mut plus_recent, "v", 5);
        assert!((codec.decode)(&plus_recent).unwrap().absorbe.is_empty());
    }

    #[test]
    fn l_eau_sur_le_feu_survit_a_la_fermeture() {
        use crate::domaine::eau::Chaudron;
        use crate::domaine::maladie::Provenance;
        let mut e = EauxSurLeFeu::default();
        e.feu.insert([1, 70, -3], 42.5);
        let pluie = Chaudron { provenance: Provenance::Pure, niveau: 2, pluie: Some(7) };
        e.chaudrons.insert([2, 64, 9], (pluie, 1234));
        let mer = Chaudron { provenance: Provenance::Mer, niveau: 3, pluie: None };
        e.chaudrons.insert([3, 64, 9], (mer, 5));
        let codec = EAUX.codec.as_ref().unwrap();
        assert_eq!((codec.decode)(&(codec.encode)(&e).unwrap()).unwrap(), e);
        // version 1 : une eau bouillie devient un chaudron pur, une eau qui chauffe reste au feu ;
        // une entrée mal formée est ignorée, une chauffe négative revient à zéro
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 1);
        m.insert(
            "eaux".into(),
            Tag::List(vec![
                Tag::LongArray(vec![1, 2]),
                Tag::LongArray(vec![0, 0, 0, -50, 0]),
                Tag::LongArray(vec![5, 5, 5, 120_000, 1]),
            ]),
        );
        let lu = (codec.decode)(&m).unwrap();
        assert_eq!(lu.feu.len(), 1);
        assert_eq!(lu.feu[&[0, 0, 0]], 0.0);
        assert_eq!(lu.chaudrons[&[5, 5, 5]].0.provenance, Provenance::Pure);
        // une provenance inconnue est ignorée
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 2);
        m.insert("chaudrons".into(), Tag::List(vec![Tag::LongArray(vec![0, 0, 0, 99, 1, 0, 0])]));
        assert!((codec.decode)(&m).unwrap().chaudrons.is_empty());
        // version 2 : une eau de pluie, datée en tics de jeu, est relue croupie (P5-B-m4) ; une eau
        // pure sans pluie reste pure
        let pure = Provenance::TOUTES.iter().position(|x| *x == Provenance::Pure).unwrap() as i64;
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 2);
        m.insert(
            "chaudrons".into(),
            Tag::List(vec![Tag::LongArray(vec![0, 0, 0, pure, 2, 500, 9]), Tag::LongArray(vec![1, 0, 0, pure, 1, i64::MIN, 9])]),
        );
        let lu = (codec.decode)(&m).unwrap();
        assert_eq!(lu.chaudrons[&[0, 0, 0]].0, Chaudron { provenance: Provenance::Lac, niveau: 2, pluie: None });
        assert_eq!(lu.chaudrons[&[1, 0, 0]].0, Chaudron { provenance: Provenance::Pure, niveau: 1, pluie: None });
        // une version plus récente est gardée telle quelle et jamais réécrite (revue S11)
        let mut plus_recent = Compound::new();
        ecrire_i64(&mut plus_recent, "v", VERSION_EAUX + 1);
        plus_recent.insert("autre".into(), Tag::Long(42));
        let lu = (codec.decode)(&plus_recent).unwrap();
        assert!(lu.feu.is_empty() && lu.chaudrons.is_empty());
        assert_eq!((codec.encode)(&lu).unwrap(), plus_recent);
    }

    #[test]
    fn une_table_plus_recente_n_est_jamais_effacee() {
        // Revue de la passe 5 (P5-C-M1) : l'air des pièces, les foyers, la glace et les cultures
        // d'une version plus récente du mod sont réécrits à l'identique.
        let mut m = Compound::new();
        ecrire_i64(&mut m, "v", 99);
        m.insert("autre".into(), Tag::Long(42));
        let air = AIR_DES_PIECES.codec.as_ref().unwrap();
        let lu = (air.decode)(&m).unwrap();
        assert!(lu.cases.is_empty() && lu.inconnu.is_some());
        assert_eq!((air.encode)(&lu).unwrap(), m);
        let foyers = FOYERS.codec.as_ref().unwrap();
        let lu = (foyers.decode)(&m).unwrap();
        assert!(lu.foyers.is_empty() && lu.inconnu.is_some());
        assert_eq!((foyers.encode)(&lu).unwrap(), m);
        let glace = GLACE.codec.as_ref().unwrap();
        let lu = (glace.decode)(&m).unwrap();
        assert!(lu.absorbe.is_empty() && lu.inconnu.is_some());
        assert_eq!((glace.encode)(&lu).unwrap(), m);
        let cultures = CULTURES.codec.as_ref().unwrap();
        let lu = (cultures.decode)(&m).unwrap();
        assert!(lu.depuis.is_empty() && lu.inconnu.is_some());
        assert_eq!((cultures.encode)(&lu).unwrap(), m);
        // La version courante fait l'aller-retour, sans `inconnu`.
        let f = FoyersSuivis { foyers: vec![([1, 2, 3], 40)], inconnu: None };
        assert_eq!((foyers.decode)(&(foyers.encode)(&f).unwrap()).unwrap(), f);
        // Une glace de version 1 (kilojoules) repart de zéro, sans être gardée.
        let mut v1 = Compound::new();
        ecrire_i64(&mut v1, "v", 1);
        assert_eq!((glace.decode)(&v1).unwrap(), GlaceEntamee::default());
    }

    #[test]
    fn la_marque_de_la_mer_survit_a_la_fermeture() {
        let codec = MER.codec.as_ref().unwrap();
        let fait = MerConvertie { version: VERSION_MER };
        assert_eq!((codec.decode)(&(codec.encode)(&fait).unwrap()).unwrap(), fait);
        let mut plus_recent = Compound::new();
        ecrire_i64(&mut plus_recent, "v", 2);
        ecrire_i64(&mut plus_recent, "conversion", 7);
        assert_eq!((codec.decode)(&plus_recent).unwrap(), MerConvertie::default());
    }

    #[test]
    fn un_verrou_empoisonne_se_reprend() {
        let m = std::sync::Arc::new(Mutex::new(5));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert!(m.is_poisoned());
        assert_eq!(*verrou(&m), 5);
        assert!(!m.is_poisoned(), "G-C6 : le poison est levé");
    }

    #[test]
    fn la_famille_se_relit_de_son_code() {
        use crate::domaine::saisons::Famille;
        // La liste suit l'énumération : un `match` sans joker refuse de compiler si une famille
        // s'ajoute, et chaque famille est à la place de son code.
        let rang = |f: Famille| match f {
            Famille::Temperee | Famille::Froide | Famille::Aride | Famille::Tropicale | Famille::Ocean => f as usize,
            Famille::Nether | Famille::End | Famille::Savane => f as usize,
        };
        for (i, &f) in FAMILLES.iter().enumerate() {
            assert_eq!(rang(f), i);
            assert_eq!(famille_depuis(f as u8), f);
        }
    }

    /// AMP-B1 : chaque famille fait l'aller-retour par la sauvegarde et la synchronisation ; un code
    /// inconnu redevient tempéré, sans devenir une autre famille.
    #[test]
    fn chaque_famille_fait_l_aller_retour_et_un_code_inconnu_est_refuse() {
        for f in FAMILLES {
            let e = EtatJoueur { famille: f as u8, ..EtatJoueur::default() };
            let relu = decoder_joueur(&encoder_joueur(&e).unwrap()).unwrap();
            assert_eq!(famille_depuis(relu.famille), f, "{f:?}");
        }
        for inconnu in [8u8, 9, 127, 200, 255] {
            let mut c = encoder_joueur(&EtatJoueur::default()).unwrap();
            c.insert("famille".into(), Tag::Byte(inconnu as i8));
            assert_eq!(decoder_joueur(&c).unwrap().famille, 0, "code {inconnu}");
        }
        assert_eq!(famille_connue(8), None);
    }

    #[test]
    fn la_temperature_du_conteneur_fait_l_aller_retour() {
        let codec = CONTENEUR.codec.as_ref().expect("codec");
        for t in [Some(3.0), Some(-6.5), None] {
            let c = (codec.encode)(&t).unwrap();
            assert_eq!((codec.decode)(&c).unwrap(), t);
        }
        // Illisible, d'un format plus récent ou hors bornes : rien, ou borné.
        let mut c = Compound::new();
        c.insert("t".into(), Tag::Float(f32::NAN.to_bits()));
        assert_eq!((codec.decode)(&c).unwrap(), None);
        c.insert("t".into(), Tag::Float(1e9f32.to_bits()));
        assert_eq!((codec.decode)(&c).unwrap(), Some(100.0));
        c.insert("v".into(), Tag::Long(2));
        assert_eq!((codec.decode)(&c).unwrap(), None);
    }

    #[test]
    fn l_activite_musique_fait_l_aller_retour_et_reste_bornee() {
        let codec = MUSIQUE.codec.as_ref().unwrap();
        let m = ActiviteMusique {
            generation: 77,
            combat_seq: 12,
            jardinage_seq: 5,
            bucheronnage_seq: 3,
            drapeaux: MUSIQUE_NEIGE | MUSIQUE_CIEL | MUSIQUE_FEU_CAMP,
        };
        let c = (codec.encode)(&m).unwrap();
        assert_eq!((codec.decode)(&c).unwrap(), m);
        let mut abime = c.clone();
        abime.insert("drapeaux".into(), Tag::Byte(-1));
        ecrire_i64(&mut abime, "combat", -50);
        let relu = (codec.decode)(&abime).unwrap();
        assert_eq!(relu.drapeaux, MUSIQUE_DRAPEAUX);
        assert_eq!(relu.combat_seq, 0);
        let mut futur = Compound::new();
        ecrire_i64(&mut futur, "v", 2);
        ecrire_i64(&mut futur, "combat", 9);
        assert_eq!((codec.decode)(&futur).unwrap(), ActiviteMusique::default());
    }
}
