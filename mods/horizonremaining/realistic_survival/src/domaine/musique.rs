//! Musique d'ambiance du mod (lot « musique ») : règles pures, sans dépendance à Horizon (ADR 0001).
//!
//! Une seule musique joue à la fois, choisie selon la priorité des situations :
//! 1. Mort (écran de mort, une fois)
//! 2. Hypothermie / Hyperthermie (seuils du corps déjà réglés dans `[corps]`)
//! 3. Combat (coup reçu ou donné, ou monstre hostile à portée ; 10 s après le dernier événement)
//! 4. Après le combat (une fois à la sortie du combat)
//! 5. Blizzard (tempête de neige à découvert)
//! 6. Grand froid (température ressentie sous −10 °C pendant 30 s, dehors)
//! 7. Pays chauds (famille aride, tropicale ou savane, dehors, de jour)
//! 8. Jardinage (2 gestes de culture en 30 s ; continue 60 s après le dernier)
//! 9. Bûcheronnage (2 bûches coupées en 30 s ; continue 60 s après la dernière)
//! 10. Veillée au feu (la nuit, près d'un feu de camp, immobile ou presque)
//! 11. Grotte (sous terre, loin de la surface ; par défaut, rien d'autre ne joue sous terre)
//! 12. Aube / Crépuscule (lever / coucher du soleil, dehors, une fois par jour au plus)
//! 13. Nuit dehors (la nuit, à découvert)
//! 14. Balade (dehors, en surface, de jour, au moins 30 blocs parcourus dans la dernière minute)
//!
//! Règles communes :
//! - rotation au hasard dans la situation, sans rejouer le dernier morceau joué ;
//! - 1 à 3 minutes de silence entre deux morceaux d'ambiance (immédiat pour mort, températures
//!   extrêmes, combat et après le combat) ;
//! - fondus de 3 s à l'entrée et à la sortie quand une situation en remplace une autre ;
//! - rien dans le Nether ni dans l'End (réglable, coupé par défaut) ;
//! - muette hors écran (`--offscreen`), tout en journalisant le choix pour les essais.

use std::collections::VecDeque;

use super::corps::EtatCorps;
use super::meteo::Hasard;
use super::reglages::Reglages;
use super::saisons::Famille;

/// Nombre de tics par seconde.
pub const TICS_PAR_SECONDE: u64 = 20;
/// Délai de grâce avant coupure d'une hypothermie, hyperthermie ou grotte (évite l'effet yo-yo).
const GRACE_FIN_SITUATION_TICS: u64 = 5 * TICS_PAR_SECONDE;
/// Fenêtre maximale pour déclencher « après le combat » après la fin d'un combat.
const EXPIRATION_APRES_COMBAT_TICS: u64 = 5 * TICS_PAR_SECONDE;

/// Les 16 situations musicales, dans leur ordre strict de priorité (indice 0 = plus prioritaire).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Situation {
    Mort = 0,
    Hypothermie = 1,
    Hyperthermie = 2,
    Combat = 3,
    ApresCombat = 4,
    Blizzard = 5,
    GrandFroid = 6,
    PaysChauds = 7,
    Jardinage = 8,
    Bucheronnage = 9,
    VeilleeAuFeu = 10,
    Grotte = 11,
    Aube = 12,
    Crepuscule = 13,
    NuitDehors = 14,
    Balade = 15,
}

impl Situation {
    pub const NOMBRE: usize = 16;

    /// Toutes les situations, par ordre décroissant de priorité.
    pub const TOUTES: [Situation; Self::NOMBRE] = [
        Situation::Mort,
        Situation::Hypothermie,
        Situation::Hyperthermie,
        Situation::Combat,
        Situation::ApresCombat,
        Situation::Blizzard,
        Situation::GrandFroid,
        Situation::PaysChauds,
        Situation::Jardinage,
        Situation::Bucheronnage,
        Situation::VeilleeAuFeu,
        Situation::Grotte,
        Situation::Aube,
        Situation::Crepuscule,
        Situation::NuitDehors,
        Situation::Balade,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Clé stable (configuration TOML et `sounds.json`).
    pub const fn cle(self) -> &'static str {
        match self {
            Situation::Mort => "mort",
            Situation::Hypothermie => "hypothermie",
            Situation::Hyperthermie => "hyperthermie",
            Situation::Combat => "combat",
            Situation::ApresCombat => "apres_combat",
            Situation::Blizzard => "blizzard",
            Situation::GrandFroid => "grand_froid",
            Situation::PaysChauds => "pays_chauds",
            Situation::Jardinage => "jardinage",
            Situation::Bucheronnage => "bucheronnage",
            Situation::VeilleeAuFeu => "veillee_au_feu",
            Situation::Grotte => "grotte",
            Situation::Aube => "aube",
            Situation::Crepuscule => "crepuscule",
            Situation::NuitDehors => "nuit_dehors",
            Situation::Balade => "balade",
        }
    }

    /// Retrouve une situation par sa clé TOML.
    pub fn depuis_cle(cle: &str) -> Option<Situation> {
        Self::TOUTES.into_iter().find(|s| s.cle() == cle)
    }

    /// Nom lisible en français (journal et `/survie`).
    pub const fn nom_fr(self) -> &'static str {
        match self {
            Situation::Mort => "mort",
            Situation::Hypothermie => "hypothermie",
            Situation::Hyperthermie => "hyperthermie",
            Situation::Combat => "combat",
            Situation::ApresCombat => "après le combat",
            Situation::Blizzard => "blizzard",
            Situation::GrandFroid => "grand froid",
            Situation::PaysChauds => "pays chauds",
            Situation::Jardinage => "jardinage",
            Situation::Bucheronnage => "bûcheronnage",
            Situation::VeilleeAuFeu => "veillée au feu",
            Situation::Grotte => "grotte",
            Situation::Aube => "aube",
            Situation::Crepuscule => "crépuscule",
            Situation::NuitDehors => "nuit dehors",
            Situation::Balade => "balade",
        }
    }

    /// Part tout de suite sans attendre le silence entre deux morceaux d'ambiance.
    pub const fn immediate(self) -> bool {
        matches!(
            self,
            Situation::Mort
                | Situation::Hypothermie
                | Situation::Hyperthermie
                | Situation::Combat
                | Situation::ApresCombat
        )
    }

    /// Une situation qui doit s'arrêter dès qu'elle n'est plus vraie (danger ou mort quitté),
    /// plutôt que de laisser finir le morceau d'ambiance.
    pub const fn coupe_des_fin(self) -> bool {
        matches!(
            self,
            Situation::Mort | Situation::Hypothermie | Situation::Hyperthermie | Situation::Combat
        )
    }
}

/// Un morceau de musique connu du mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Morceau {
    pub situation: Situation,
    /// Nom du fichier sans extension (ex. `jardinage-flow-1-houe-lente`).
    pub slug: &'static str,
    /// Événement `sounds.json` propre à ce morceau.
    pub evenement: &'static str,
    /// Nom français (pour le journal et l'affichage).
    pub nom_fr: &'static str,
    /// Nom anglais.
    pub nom_en: &'static str,
    /// Durée approximative en secondes (sert hors écran et comme garde-fou).
    pub duree_s: u32,
}

/// Catalogue des 26 morceaux (correspond à `LISEZMOI.md` et `outils/musiques.py`).
pub const MORCEAUX: &[Morceau] = &[
    // Mort
    Morceau {
        situation: Situation::Mort,
        slug: "mort-a",
        evenement: "realistic_survival:music.piste.mort_a",
        nom_fr: "Ce qui reste",
        nom_en: "What Remains",
        duree_s: 30,
    },
    Morceau {
        situation: Situation::Mort,
        slug: "mort-b",
        evenement: "realistic_survival:music.piste.mort_b",
        nom_fr: "Retour à la terre",
        nom_en: "Return to the Earth",
        duree_s: 30,
    },
    // Hypothermie
    Morceau {
        situation: Situation::Hypothermie,
        slug: "hypothermie",
        evenement: "realistic_survival:music.piste.hypothermie",
        nom_fr: "Le Dernier Frisson",
        nom_en: "The Last Shiver",
        duree_s: 58,
    },
    // Hyperthermie
    Morceau {
        situation: Situation::Hyperthermie,
        slug: "hyperthermie",
        evenement: "realistic_survival:music.piste.hyperthermie",
        nom_fr: "La Fièvre blanche",
        nom_en: "White Fever",
        duree_s: 76,
    },
    // Combat
    Morceau {
        situation: Situation::Combat,
        slug: "combat-a",
        evenement: "realistic_survival:music.piste.combat_a",
        nom_fr: "Le Fer et la Peur",
        nom_en: "Iron and Fear",
        duree_s: 175,
    },
    Morceau {
        situation: Situation::Combat,
        slug: "combat-b",
        evenement: "realistic_survival:music.piste.combat_b",
        nom_fr: "Tenir la ligne",
        nom_en: "Hold the Line",
        duree_s: 179,
    },
    // Après le combat
    Morceau {
        situation: Situation::ApresCombat,
        slug: "apres-combat",
        evenement: "realistic_survival:music.piste.apres_combat",
        nom_fr: "Reprendre son souffle",
        nom_en: "Catching One's Breath",
        duree_s: 21,
    },
    // Blizzard
    Morceau {
        situation: Situation::Blizzard,
        slug: "blizzard",
        evenement: "realistic_survival:music.piste.blizzard",
        nom_fr: "La Bouche du nord",
        nom_en: "Mouth of the North",
        duree_s: 120,
    },
    // Grand froid
    Morceau {
        situation: Situation::GrandFroid,
        slug: "grand-froid-a",
        evenement: "realistic_survival:music.piste.grand_froid_a",
        nom_fr: "Souffle de givre",
        nom_en: "Breath of Frost",
        duree_s: 173,
    },
    Morceau {
        situation: Situation::GrandFroid,
        slug: "grand-froid-b",
        evenement: "realistic_survival:music.piste.grand_froid_b",
        nom_fr: "Le Lac immobile",
        nom_en: "The Still Lake",
        duree_s: 175,
    },
    // Pays chauds
    Morceau {
        situation: Situation::PaysChauds,
        slug: "pays-chauds-a",
        evenement: "realistic_survival:music.piste.pays_chauds_a",
        nom_fr: "Les Puits du sud",
        nom_en: "Wells of the South",
        duree_s: 179,
    },
    Morceau {
        situation: Situation::PaysChauds,
        slug: "pays-chauds-b",
        evenement: "realistic_survival:music.piste.pays_chauds_b",
        nom_fr: "Caravane de midi",
        nom_en: "Noon Caravan",
        duree_s: 175,
    },
    // Jardinage
    Morceau {
        situation: Situation::Jardinage,
        slug: "jardinage-flow-1-houe-lente",
        evenement: "realistic_survival:music.piste.jardinage_flow_1_houe_lente",
        nom_fr: "La Houe et le Souffle",
        nom_en: "The Hoe and the Breath",
        duree_s: 117,
    },
    Morceau {
        situation: Situation::Jardinage,
        slug: "jardinage-flow-2-bourdon",
        evenement: "realistic_survival:music.piste.jardinage_flow_2_bourdon",
        nom_fr: "Terre grave",
        nom_en: "Deep Earth",
        duree_s: 120,
    },
    Morceau {
        situation: Situation::Jardinage,
        slug: "jardinage-flow-3-voix-seule",
        evenement: "realistic_survival:music.piste.jardinage_flow_3_voix_seule",
        nom_fr: "Celle qui sarcle",
        nom_en: "She Who Tends the Rows",
        duree_s: 120,
    },
    Morceau {
        situation: Situation::Jardinage,
        slug: "jardinage-flow-4-equipe",
        evenement: "realistic_survival:music.piste.jardinage_flow_4_equipe",
        nom_fr: "Les Bras du sillon",
        nom_en: "Arms of the Furrow",
        duree_s: 119,
    },
    // Bûcheronnage
    Morceau {
        situation: Situation::Bucheronnage,
        slug: "bucheronnage",
        evenement: "realistic_survival:music.piste.bucheronnage",
        nom_fr: "Le Chant de la cognée",
        nom_en: "Song of the Axe",
        duree_s: 118,
    },
    // Veillée au feu
    Morceau {
        situation: Situation::VeilleeAuFeu,
        slug: "veillee-au-feu",
        evenement: "realistic_survival:music.piste.veillee_au_feu",
        nom_fr: "Braises",
        nom_en: "Embers",
        duree_s: 119,
    },
    // Grotte
    Morceau {
        situation: Situation::Grotte,
        slug: "grotte",
        evenement: "realistic_survival:music.piste.grotte",
        nom_fr: "Le Ventre de la pierre",
        nom_en: "The Belly of the Stone",
        duree_s: 120,
    },
    Morceau {
        situation: Situation::Grotte,
        slug: "grotte-longue-a",
        evenement: "realistic_survival:music.piste.grotte_longue_a",
        nom_fr: "Le Silence d'en bas",
        nom_en: "The Silence Below",
        duree_s: 291,
    },
    Morceau {
        situation: Situation::Grotte,
        slug: "grotte-longue-b",
        evenement: "realistic_survival:music.piste.grotte_longue_b",
        nom_fr: "Les Eaux dormantes",
        nom_en: "Sleeping Waters",
        duree_s: 298,
    },
    // Aube
    Morceau {
        situation: Situation::Aube,
        slug: "aube",
        evenement: "realistic_survival:music.piste.aube",
        nom_fr: "Ce que la nuit rend",
        nom_en: "What the Night Gives Back",
        duree_s: 90,
    },
    // Crépuscule
    Morceau {
        situation: Situation::Crepuscule,
        slug: "crepuscule",
        evenement: "realistic_survival:music.piste.crepuscule",
        nom_fr: "L'Heure des ombres longues",
        nom_en: "The Hour of Long Shadows",
        duree_s: 120,
    },
    // Nuit dehors
    Morceau {
        situation: Situation::NuitDehors,
        slug: "nuit-dehors",
        evenement: "realistic_survival:music.piste.nuit_dehors",
        nom_fr: "Le Ciel sans toit",
        nom_en: "The Roofless Sky",
        duree_s: 120,
    },
    // Balade
    Morceau {
        situation: Situation::Balade,
        slug: "balade-a",
        evenement: "realistic_survival:music.piste.balade_a",
        nom_fr: "Le Chemin sans hâte",
        nom_en: "The Unhurried Path",
        duree_s: 178,
    },
    Morceau {
        situation: Situation::Balade,
        slug: "balade-b",
        evenement: "realistic_survival:music.piste.balade_b",
        nom_fr: "L'Air des sentes",
        nom_en: "Air of the Byways",
        duree_s: 178,
    },
];

/// Les morceaux d'une situation.
pub fn morceaux_de(situation: Situation) -> Vec<&'static Morceau> {
    MORCEAUX.iter().filter(|m| m.situation == situation).collect()
}

/// Tous les réglages de la musique d'ambiance (section `[musique]` de `realistic_survival.toml`).
#[derive(Clone, Debug, PartialEq)]
pub struct ReglagesMusique {
    /// Interrupteur général de la musique d'ambiance du mod.
    pub actif: bool,
    /// Volume propre à la musique du mod, de 0 à 1 (s'ajoute au curseur Musique du jeu).
    pub volume: f32,
    /// Défaut à confirmer par Kolann : autorise la grotte sous terre (rien d'autre ne joue sous terre).
    pub sous_terre: bool,
    /// Défaut à confirmer par Kolann : silence dans le Nether.
    pub nether: bool,
    /// Défaut à confirmer par Kolann : silence dans l'End.
    pub end: bool,
    /// Interrupteur individuel par situation (`Situation::index()`).
    pub situations: [bool; Situation::NOMBRE],
    /// Silence minimal entre deux morceaux d'ambiance, en secondes (défaut : 60 s = 1 min).
    pub silence_min_s: u32,
    /// Silence maximal entre deux morceaux d'ambiance, en secondes (défaut : 180 s = 3 min).
    pub silence_max_s: u32,
    /// Durée du fondu d'entrée et de sortie lors d'un remplacement de situation, en secondes (défaut : 3 s).
    pub fondu_s: f32,
    /// Distance maximale (blocs) d'un monstre hostile qui vise le joueur pour déclencher le combat.
    pub distance_combat: f32,
    /// Durée (s) sans événement avant la fin du combat (et le départ d'« après le combat »).
    pub fin_combat_s: u32,
    /// Vent minimal (km/h) sous la neige à découvert pour compter un blizzard.
    pub vent_blizzard_kmh: f32,
    /// Température ressentie (°C) en dessous de laquelle le grand froid commence à compter.
    pub seuil_grand_froid: f32,
    /// Durée continue (s) sous `seuil_grand_froid` dehors pour déclencher le grand froid.
    pub duree_grand_froid_s: u32,
    /// Nombre de gestes de culture (houe, semis, récolte) requis pour déclencher le jardinage.
    pub gestes_jardinage: u32,
    /// Fenêtre (s) dans laquelle compter les gestes de jardinage.
    pub fenetre_jardinage_s: u32,
    /// Poursuite (s) du jardinage après le dernier geste.
    pub suite_jardinage_s: u32,
    /// Nombre de bûches coupées requis pour déclencher le bûcheronnage.
    pub buches_bucheronnage: u32,
    /// Fenêtre (s) dans laquelle compter les bûches coupées.
    pub fenetre_bucheronnage_s: u32,
    /// Poursuite (s) du bûcheronnage après la dernière bûche.
    pub suite_bucheronnage_s: u32,
    /// Rayon (blocs) autour d'un feu de camp allumé pour la veillée au feu.
    pub rayon_feu_camp: u32,
    /// Déplacement maximal (blocs sur 5 s) pour compter « immobile ou presque » à la veillée.
    pub deplacement_veillee_max: f32,
    /// Profondeur minimale sous la surface (blocs sous la carte de hauteur) pour la grotte.
    pub profondeur_grotte: u32,
    /// Heure solaire de début et de fin de l'aube (lever à 6 h).
    pub aube_debut: f32,
    pub aube_fin: f32,
    /// Heure solaire de début et de fin du crépuscule (coucher à 18 h).
    pub crepuscule_debut: f32,
    pub crepuscule_fin: f32,
    /// Distance minimale parcourue (blocs) pour déclencher la balade.
    pub distance_balade: f32,
    /// Fenêtre (s) sur laquelle compter la distance de balade.
    pub fenetre_balade_s: u32,
}

impl Default for ReglagesMusique {
    fn default() -> Self {
        ReglagesMusique {
            actif: true,
            volume: 1.0,
            sous_terre: true,
            nether: false,
            end: false,
            situations: [true; Situation::NOMBRE],
            silence_min_s: 60,
            silence_max_s: 180,
            fondu_s: 3.0,
            distance_combat: 16.0,
            fin_combat_s: 10,
            vent_blizzard_kmh: 35.0,
            seuil_grand_froid: -10.0,
            duree_grand_froid_s: 30,
            gestes_jardinage: 2,
            fenetre_jardinage_s: 30,
            suite_jardinage_s: 60,
            buches_bucheronnage: 2,
            fenetre_bucheronnage_s: 30,
            suite_bucheronnage_s: 60,
            rayon_feu_camp: 6,
            deplacement_veillee_max: 2.0,
            profondeur_grotte: 16,
            aube_debut: 5.5,
            aube_fin: 7.5,
            crepuscule_debut: 17.5,
            crepuscule_fin: 19.5,
            distance_balade: 30.0,
            fenetre_balade_s: 60,
        }
    }
}

impl ReglagesMusique {
    pub fn situation_active(&self, s: Situation) -> bool {
        self.situations[s.index()]
    }

    pub fn definir_situation(&mut self, s: Situation, actif: bool) {
        self.situations[s.index()] = actif;
    }

    pub fn volume_borne(&self) -> f32 {
        if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// Convertit une durée de fondu en secondes vers un nombre de tics borné (0..600).
pub fn fondu_en_tics(secondes: f32) -> u32 {
    if !secondes.is_finite() {
        return 0;
    }
    (secondes.clamp(0.0, 30.0) * TICS_PAR_SECONDE as f32).round() as u32
}

/// État du monde et du joueur vu au tic courant (fourni par l'adaptateur client).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContexteMusique {
    /// Horloge monotone en tics client (20 tics = 1 s).
    pub tic: u64,
    /// Jour du calendrier (pour « une fois par jour » sur aube et crépuscule).
    pub jour: i64,
    /// Heure solaire (0..24 : 6 h lever, 12 h midi, 18 h coucher).
    pub heure_solaire: f32,
    /// Famille de climat du lieu.
    pub famille: Famille,
    /// Le joueur est sous terre (> 6 blocs pleins au-dessus, sans ciel).
    pub sous_terre: bool,
    /// Profondeur sous la surface (`hauteur_surface - y`), en blocs.
    pub profondeur_surface: f32,
    /// Le joueur est à l'abri (pièce fermée).
    pub abri: bool,
    /// Le ciel est visible au-dessus du joueur.
    pub ciel_visible: bool,
    /// Il neige chez le joueur.
    pub neige: bool,
    /// Orage chez le joueur.
    pub orage: bool,
    /// Vent local en km/h (tempête comprise).
    pub vent_kmh: f32,
    /// Température ressentie en °C.
    pub t_res: f32,
    /// État du corps (calculé par `corps::etat` avec les seuils du mod ; `Normal` si température coupée).
    pub etat_corps: EtatCorps,
    /// L'écran de mort est affiché (ou le joueur est mort).
    pub ecran_mort: bool,
    /// Un feu de camp allumé se trouve dans le rayon réglé.
    pub pres_feu_camp: bool,
    /// Position du joueur `(x, z)` pour la marche (balade) et l'immobilité (veillée au feu).
    pub position_xz: [f64; 2],
    /// Le jeu tourne hors écran (`--offscreen`) : muet, mais la machine tourne et journalise.
    pub hors_ecran: bool,
    /// Le jeu est en pause : les minuteries n'avancent pas.
    pub en_pause: bool,
}

impl Default for ContexteMusique {
    fn default() -> Self {
        ContexteMusique {
            tic: 0,
            jour: 0,
            heure_solaire: 12.0,
            famille: Famille::Temperee,
            sous_terre: false,
            profondeur_surface: 0.0,
            abri: false,
            ciel_visible: true,
            neige: false,
            orage: false,
            vent_kmh: 0.0,
            t_res: 20.0,
            etat_corps: EtatCorps::Normal,
            ecran_mort: false,
            pres_feu_camp: false,
            position_xz: [0.0, 0.0],
            hors_ecran: false,
            en_pause: false,
        }
    }
}

/// Motif structuré d'un lancement ou d'un arrêt de musique (ADR 0001 : le domaine ne porte pas
/// de texte d'interface ; `jeu::musique` traduit chaque variante dans la langue du client, tandis
/// que `Display` garde le français pour le journal de diagnostic).
#[derive(Clone, Debug, PartialEq)]
pub enum MotifMusique {
    Aucune,
    FinMorceau(&'static Morceau, Situation),
    AmbianceCoupee,
    MusiqueCoupee,
    VolumeNul,
    SilenceNether,
    SilenceEnd,
    SilenceSousTerre,
    SituationCoupee(Situation),
    EcranMort,
    PassageSousTerre,
    RetourSurface,
    FinCombat,
    FinSituation(Situation),
    Grotte { profondeur: f32, seuil: u32 },
    Corps(EtatCorps),
    CombatEnCours,
    SortieCombat,
    Blizzard { vent_kmh: f32 },
    GrandFroid { t_res: f32, seuil: f32, duree_s: u32 },
    PaysChauds(Famille),
    Jardinage,
    Bucheronnage,
    Veillee { deplacement: f32 },
    Aube { jour: i64 },
    Crepuscule { jour: i64 },
    NuitDehors,
    Balade { dist: f32, fenetre_s: u32 },
    AudioRefuse,
    JoueurAbsent,
}

impl std::fmt::Display for MotifMusique {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            MotifMusique::Aucune => write!(f, "aucune musique lancée"),
            MotifMusique::FinMorceau(m, s) => write!(f, "fin du morceau « {} » ({})", m.nom_fr, s.nom_fr()),
            MotifMusique::AmbianceCoupee => write!(f, "module ambiance coupé ([modules] ambiance = false)"),
            MotifMusique::MusiqueCoupee => write!(f, "musique du mod coupée ([musique] actif = false)"),
            MotifMusique::VolumeNul => write!(f, "volume de la musique du mod à 0\u{a0}%"),
            MotifMusique::SilenceNether => write!(f, "silence dans le Nether"),
            MotifMusique::SilenceEnd => write!(f, "silence dans l'End"),
            MotifMusique::SilenceSousTerre => write!(f, "silence sous terre (réglage)"),
            MotifMusique::SituationCoupee(s) => write!(f, "situation « {} » coupée dans les réglages", s.nom_fr()),
            MotifMusique::EcranMort => write!(f, "écran de mort"),
            MotifMusique::PassageSousTerre => write!(f, "passage sous terre"),
            MotifMusique::RetourSurface => write!(f, "retour à la surface"),
            MotifMusique::FinCombat => write!(f, "fin du combat"),
            MotifMusique::FinSituation(s) => write!(f, "fin de la situation « {} »", s.nom_fr()),
            MotifMusique::Grotte { profondeur, seuil } => {
                write!(f, "sous terre à {profondeur:.0} blocs de la surface (seuil {seuil} blocs)")
            }
            MotifMusique::Corps(e) => write!(
                f,
                "{}",
                match e {
                    EtatCorps::Hypothermie => "hypothermie",
                    EtatCorps::HypothermieSevere => "hypothermie sévère",
                    EtatCorps::MortFroid => "froid mortel",
                    EtatCorps::Hyperthermie => "hyperthermie",
                    EtatCorps::CoupDeChaleur => "coup de chaleur",
                    _ => "chaleur mortelle",
                }
            ),
            MotifMusique::CombatEnCours => write!(f, "combat en cours"),
            MotifMusique::SortieCombat => write!(f, "sortie de combat"),
            MotifMusique::Blizzard { vent_kmh } => write!(f, "tempête de neige à découvert (vent {vent_kmh:.0}\u{a0}km/h)"),
            MotifMusique::GrandFroid { t_res, seuil, duree_s } => {
                write!(f, "ressenti {}\u{a0}°C sous {seuil:.0}\u{a0}°C depuis {duree_s}\u{a0}s dehors", decimal_fr(t_res))
            }
            MotifMusique::PaysChauds(fam) => write!(
                f,
                "{} dehors de jour",
                match fam {
                    Famille::Aride => "climat aride",
                    Famille::Tropicale => "climat tropical",
                    Famille::Savane => "savane",
                    _ => "pays chaud",
                }
            ),
            MotifMusique::Jardinage => write!(f, "gestes de culture répétés"),
            MotifMusique::Bucheronnage => write!(f, "coupe de bûches répétée"),
            MotifMusique::Veillee { deplacement } => {
                let unite = if (deplacement * 10.0).round() < 20.0 { "bloc" } else { "blocs" };
                write!(f, "nuit près d'un feu de camp (déplacement {}\u{a0}{unite})", decimal_fr(deplacement))
            }
            MotifMusique::Aube { jour } => write!(f, "lever du soleil (jour {jour})"),
            MotifMusique::Crepuscule { jour } => write!(f, "coucher du soleil (jour {jour})"),
            MotifMusique::NuitDehors => write!(f, "nuit à découvert"),
            MotifMusique::Balade { dist, fenetre_s } => {
                let unite = if dist.round() < 2.0 { "bloc" } else { "blocs" };
                write!(f, "marche dehors de jour ({dist:.0}\u{a0}{unite} en {fenetre_s}\u{a0}s)")
            }
            MotifMusique::AudioRefuse => write!(f, "lecture refusée par le moteur audio"),
            MotifMusique::JoueurAbsent => write!(f, "joueur local absent"),
        }
    }
}

/// Décision rendue par `LecteurMusique::avancer` quand l'état sonore doit changer.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionMusique {
    /// Lancer ce morceau ; si `fondu_sortie_precedent_s > 0`, l'ancien morceau sort en fondu.
    Jouer {
        situation: Situation,
        morceau: &'static Morceau,
        fondu_entree_s: f32,
        fondu_sortie_precedent_s: f32,
        raison: MotifMusique,
    },
    /// Arrêter le morceau en cours (en fondu si `fondu_sortie_s > 0`).
    Arreter {
        fondu_sortie_s: f32,
        raison: MotifMusique,
    },
}

/// Instantané lisible par le journal et la commande `/survie`.
#[derive(Clone, Debug, PartialEq)]
pub struct EtatLecture {
    pub en_cours: Option<(Situation, &'static Morceau, MotifMusique)>,
    pub silence_restant_s: u32,
    pub hors_ecran: bool,
    pub derniere_raison: MotifMusique,
    pub combat_actif: bool,
    pub jardinage_actif: bool,
    pub bucheronnage_actif: bool,
    pub distance_balade: f32,
}

/// Nombre maximal de gestes retenus dans une fenêtre glissante (borne mémoire).
const MAX_GESTES_FENETRE: usize = 64;
/// Pas maximal en blocs entre deux tics compté comme de la marche (au-delà : téléportation ignorée).
const PAS_MAX_PAR_TIC: f64 = 3.0;
/// Nombre maximal d'échantillons de marche conservés (1 échantillon par seconde, 10 minutes max).
const MAX_PAS_MEMOIRE: usize = 600;

/// Un morceau en cours de lecture dans le lecteur.
#[derive(Clone, Debug)]
struct EnCours {
    situation: Situation,
    morceau: &'static Morceau,
    debut_tic: u64,
    raison: MotifMusique,
}

/// Fenêtre glissante de gestes (jardinage ou bûcheronnage).
#[derive(Clone, Debug, Default)]
struct ActiviteGestes {
    gestes: VecDeque<u64>,
    actif_jusqua: Option<u64>,
}

impl ActiviteGestes {
    fn enregistrer(&mut self, tic: u64, nombre: u32, seuil: u32, fenetre_s: u32, suite_s: u32) {
        let fenetre_tics = u64::from(fenetre_s) * TICS_PAR_SECONDE;
        let suite_tics = u64::from(suite_s) * TICS_PAR_SECONDE;
        self.purger(tic, fenetre_tics);
        let ajout = (nombre as usize).min(MAX_GESTES_FENETRE);
        for _ in 0..ajout {
            if self.gestes.len() >= MAX_GESTES_FENETRE {
                self.gestes.pop_front();
            }
            self.gestes.push_back(tic);
        }
        let deja_actif = self.actif_jusqua.is_some_and(|fin| tic < fin);
        if deja_actif || self.gestes.len() >= seuil.max(1) as usize {
            self.actif_jusqua = Some(tic.saturating_add(suite_tics));
        }
    }

    fn purger(&mut self, tic: u64, fenetre_tics: u64) {
        while let Some(&t) = self.gestes.front() {
            if tic.saturating_sub(t) > fenetre_tics {
                self.gestes.pop_front();
            } else {
                break;
            }
        }
    }

    fn actif(&mut self, tic: u64, fenetre_s: u32) -> bool {
        self.purger(tic, u64::from(fenetre_s) * TICS_PAR_SECONDE);
        match self.actif_jusqua {
            Some(fin) if tic < fin => true,
            Some(_) => {
                self.actif_jusqua = None;
                false
            }
            None => false,
        }
    }
}

/// Suivi du déplacement (marche pour la balade, immobilité pour la veillée au feu).
#[derive(Clone, Debug, Default)]
struct Deplacement {
    derniere_pos: Option<[f64; 2]>,
    dernier_echantillon_tic: Option<u64>,
    accumule_seconde: f64,
    /// Paires `(tic_seconde, distance_blocs)` une fois par seconde.
    secondes: VecDeque<(u64, f32)>,
}

impl Deplacement {
    fn avancer(&mut self, tic: u64, pos: [f64; 2], fenetre_max_s: u32) {
        if !pos[0].is_finite() || !pos[1].is_finite() {
            return;
        }
        if let Some(avant) = self.derniere_pos {
            let dx = pos[0] - avant[0];
            let dz = pos[1] - avant[1];
            let d = (dx * dx + dz * dz).sqrt();
            if d.is_finite() && d <= PAS_MAX_PAR_TIC {
                self.accumule_seconde += d;
            }
        }
        self.derniere_pos = Some(pos);
        let debut = *self.dernier_echantillon_tic.get_or_insert(tic);
        if tic.saturating_sub(debut) >= TICS_PAR_SECONDE {
            if self.secondes.len() >= MAX_PAS_MEMOIRE {
                self.secondes.pop_front();
            }
            self.secondes.push_back((tic, self.accumule_seconde as f32));
            self.accumule_seconde = 0.0;
            self.dernier_echantillon_tic = Some(tic);
        }
        let garder_tics = u64::from(fenetre_max_s.max(10)) * TICS_PAR_SECONDE;
        while let Some(&(t, _)) = self.secondes.front() {
            if tic.saturating_sub(t) > garder_tics {
                self.secondes.pop_front();
            } else {
                break;
            }
        }
    }

    fn distance_sur(&self, tic: u64, fenetre_s: u32) -> f32 {
        let fenetre_tics = u64::from(fenetre_s) * TICS_PAR_SECONDE;
        let passe: f32 = self
            .secondes
            .iter()
            .filter(|&&(t, _)| tic.saturating_sub(t) <= fenetre_tics)
            .map(|&(_, d)| d)
            .sum();
        passe + self.accumule_seconde as f32
    }
}

/// Machine à états pure du choix musical.
#[derive(Clone, Debug)]
pub struct LecteurMusique {
    hasard: Hasard,
    en_cours: Option<EnCours>,
    /// Dernier indice joué dans `morceaux_de(s)` pour chaque situation (évite la répétition).
    dernier_morceau: [Option<usize>; Situation::NOMBRE],
    /// Fin du silence en cours (en tics), s'il y en a un.
    silence_jusqua: Option<u64>,
    /// Combat : tic de fin de combat (dernier événement + `fin_combat_s`).
    combat_jusqua: Option<u64>,
    /// Était en combat au tic précédent (pour déclencher « après le combat » une fois à la sortie).
    etait_en_combat: bool,
    /// « Après le combat » en attente d'être joué une fois, valable jusqu'à ce tic.
    apres_combat_jusqua: Option<u64>,
    /// Mort déjà jouée pour l'écran de mort actuel.
    mort_jouee: bool,
    /// Dernier jour où l'aube a joué.
    dernier_jour_aube: Option<i64>,
    /// Dernier jour où le crépuscule a joué.
    dernier_jour_crepuscule: Option<i64>,
    /// Début de l'exposition continue au grand froid dehors (en tics).
    grand_froid_depuis: Option<u64>,
    /// Fenêtres d'activité (jardinage, bûcheronnage) et déplacement.
    jardinage: ActiviteGestes,
    bucheronnage: ActiviteGestes,
    deplacement: Deplacement,
    /// Dernière raison journalisée et dernier indicateur hors écran.
    derniere_raison: MotifMusique,
    hors_ecran: bool,
    /// Début de l'absence de la situation en cours (grâce anti-rebond pour hypothermie/hyperthermie/grotte).
    fin_situation_depuis: Option<u64>,
}

impl LecteurMusique {
    pub fn new(graine: u64) -> Self {
        LecteurMusique {
            hasard: Hasard::new(graine ^ 0x4D55_5349_5155_4501),
            en_cours: None,
            dernier_morceau: [None; Situation::NOMBRE],
            silence_jusqua: None,
            combat_jusqua: None,
            etait_en_combat: false,
            apres_combat_jusqua: None,
            mort_jouee: false,
            dernier_jour_aube: None,
            dernier_jour_crepuscule: None,
            grand_froid_depuis: None,
            jardinage: ActiviteGestes::default(),
            bucheronnage: ActiviteGestes::default(),
            deplacement: Deplacement::default(),
            derniere_raison: MotifMusique::Aucune,
            hors_ecran: false,
            fin_situation_depuis: None,
        }
    }

    /// Signale un événement de combat (coup reçu, coup donné, ou monstre hostile à portée qui vise).
    pub fn signaler_combat(&mut self, tic: u64, r: &ReglagesMusique) {
        let fin = tic.saturating_add(u64::from(r.fin_combat_s.max(1)) * TICS_PAR_SECONDE);
        self.combat_jusqua = Some(self.combat_jusqua.map_or(fin, |a| a.max(fin)));
        self.apres_combat_jusqua = None;
    }

    /// Signale un ou plusieurs gestes de culture (houe, semis, récolte).
    pub fn signaler_jardinage(&mut self, tic: u64, nombre: u32, r: &ReglagesMusique) {
        if nombre == 0 {
            return;
        }
        self.jardinage.enregistrer(
            tic,
            nombre,
            r.gestes_jardinage,
            r.fenetre_jardinage_s,
            r.suite_jardinage_s,
        );
    }

    /// Signale une ou plusieurs bûches coupées.
    pub fn signaler_bucheronnage(&mut self, tic: u64, nombre: u32, r: &ReglagesMusique) {
        if nombre == 0 {
            return;
        }
        self.bucheronnage.enregistrer(
            tic,
            nombre,
            r.buches_bucheronnage,
            r.fenetre_bucheronnage_s,
            r.suite_bucheronnage_s,
        );
    }

    /// Instantané lisible pour `/survie` et le journal.
    pub fn etat(&self, tic: u64, r: &ReglagesMusique) -> EtatLecture {
        let silence_restant_s = match self.silence_jusqua {
            Some(fin) if fin > tic => (fin - tic).div_ceil(TICS_PAR_SECONDE),
            _ => 0,
        } as u32;
        EtatLecture {
            en_cours: self.en_cours.as_ref().map(|e| (e.situation, e.morceau, e.raison.clone())),
            silence_restant_s,
            hors_ecran: self.hors_ecran,
            derniere_raison: self.derniere_raison.clone(),
            combat_actif: self.combat_jusqua.is_some_and(|fin| tic < fin),
            jardinage_actif: self.jardinage.actif_jusqua.is_some_and(|fin| tic < fin),
            bucheronnage_actif: self.bucheronnage.actif_jusqua.is_some_and(|fin| tic < fin),
            distance_balade: self.deplacement.distance_sur(tic, r.fenetre_balade_s),
        }
    }

    /// Est-ce que le mod joue actuellement un morceau ? (sert à remplacer la musique vanilla seulement
    /// pendant que la nôtre joue).
    pub fn joue(&self) -> bool {
        self.en_cours.is_some()
    }

    /// Interrompt la piste suivie sans démarrer de silence (ex. perte momentanée du joueur local).
    pub fn interrompre(&mut self, raison: MotifMusique) {
        if self.en_cours.take().is_some() {
            self.derniere_raison = raison;
        }
    }

    /// Abandonne la piste qui vient d'échouer au lancement audio et lance un silence pour éviter
    /// toute boucle de relance.
    pub fn abandonner_piste(&mut self, tic: u64, rm: &ReglagesMusique, raison: MotifMusique) {
        if self.en_cours.take().is_some() {
            self.demarrer_silence(tic, rm);
            self.derniere_raison = raison;
        }
    }

    /// Fait avancer la machine d'un tic.
    ///
    /// `piste_terminee` : vrai si le moteur audio indique que le morceau en cours s'est achevé
    /// (ou en mode hors écran, si sa durée est écoulée).
    pub fn avancer(
        &mut self,
        ctx: &ContexteMusique,
        r: &Reglages,
        piste_terminee: bool,
    ) -> Option<ActionMusique> {
        self.hors_ecran = ctx.hors_ecran;
        let rm = &r.musique;

        // Traiter une fin de piste audio même pendant la pause : la musique continue en pause dans
        // Horizon, donc ignorer `piste_terminee` ici gèlerait définitivement le lecteur.
        if piste_terminee && let Some(ec) = self.en_cours.take() {
            let s = ec.situation;
            if !s.immediate() || s == Situation::ApresCombat {
                self.demarrer_silence(ctx.tic, rm);
            }
            self.derniere_raison = MotifMusique::FinMorceau(ec.morceau, s);
        }

        if ctx.en_pause {
            return None;
        }

        // 1. Suivi du déplacement, du grand froid, de la mort et de la sortie de combat.
        self.deplacement.avancer(ctx.tic, ctx.position_xz, rm.fenetre_balade_s);

        if !ctx.ecran_mort {
            self.mort_jouee = false;
        } else {
            // Mort : annule un combat ou « après le combat » en attente.
            self.combat_jusqua = None;
            self.etait_en_combat = false;
            self.apres_combat_jusqua = None;
        }

        let dehors = !ctx.sous_terre && !ctx.abri;
        if dehors && ctx.t_res.is_finite() && ctx.t_res < rm.seuil_grand_froid {
            self.grand_froid_depuis.get_or_insert(ctx.tic);
        } else {
            self.grand_froid_depuis = None;
        }

        let combat_actif = match self.combat_jusqua {
            Some(fin) if ctx.tic < fin => true,
            Some(_) => {
                self.combat_jusqua = None;
                false
            }
            None => false,
        };
        let dimension_muette =
            (ctx.famille == Famille::Nether && !rm.nether) || (ctx.famille == Famille::End && !rm.end);
        let combat_autorise = r.modules.ambiance
            && rm.actif
            && rm.situation_active(Situation::Combat)
            && rm.situation_active(Situation::ApresCombat)
            && !dimension_muette
            && !ctx.sous_terre;
        if self.etait_en_combat && !combat_actif && !ctx.ecran_mort && combat_autorise {
            self.apres_combat_jusqua = Some(ctx.tic.saturating_add(EXPIRATION_APRES_COMBAT_TICS));
        }
        if self.apres_combat_jusqua.is_some_and(|fin| ctx.tic >= fin) {
            self.apres_combat_jusqua = None;
        }
        self.etait_en_combat = combat_actif;

        // 2. Coupure générale (ambiance, musique coupée ou volume à 0 hors essai sans écran).
        if !r.modules.ambiance {
            return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, false, MotifMusique::AmbianceCoupee);
        }
        if !rm.actif {
            return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, false, MotifMusique::MusiqueCoupee);
        }
        if !ctx.hors_ecran && rm.volume_borne() <= 0.0 {
            return self.arreter_si_en_cours(ctx.tic, rm, 0.5, false, MotifMusique::VolumeNul);
        }

        // 3. Fin naturelle du morceau en cours (durée hors écran, ou garde-fou si le moteur audio
        //    ne signale pas la fin dans les 30 s au-delà de la durée du morceau).
        if let Some(ref ec) = self.en_cours {
            let duree_tics = u64::from(ec.morceau.duree_s.max(1)) * TICS_PAR_SECONDE;
            let ecoule = ctx.tic.saturating_sub(ec.debut_tic);
            let fini_hors_ecran = ctx.hors_ecran && ecoule >= duree_tics;
            let depasse_garde_fou = ecoule >= duree_tics.saturating_add(30 * TICS_PAR_SECONDE);
            if fini_hors_ecran || depasse_garde_fou {
                let s = ec.situation;
                let morceau = ec.morceau;
                self.en_cours = None;
                self.fin_situation_depuis = None;
                if !s.immediate() || s == Situation::ApresCombat {
                    self.demarrer_silence(ctx.tic, rm);
                }
                self.derniere_raison = MotifMusique::FinMorceau(morceau, s);
            }
        }

        // 4. Restrictions de dimension (Nether et End muets par défaut).
        if ctx.famille == Famille::Nether && !rm.nether {
            return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::SilenceNether);
        }
        if ctx.famille == Famille::End && !rm.end {
            return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::SilenceEnd);
        }

        // 5. Sous terre : par défaut, seule la grotte joue sous terre ; si `sous_terre = false`, rien.
        if ctx.sous_terre && !rm.sous_terre {
            return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::SilenceSousTerre);
        }

        // 6. Déterminer la situation la plus prioritaire éligible maintenant.
        let eligible = self.situation_eligible(ctx, r, combat_actif);

        // 7. Si un morceau est déjà en cours :
        if let Some(ec) = self.en_cours.clone() {
            // 7a. Sa situation vient d'être coupée dans les réglages.
            if !rm.situation_active(ec.situation) {
                return self.arreter_si_en_cours(
                    ctx.tic,
                    rm,
                    rm.fondu_s,
                    false,
                    MotifMusique::SituationCoupee(ec.situation),
                );
            }
            // 7a bis. Écran de mort : coupe immédiatement toute musique autre que Mort (ex. Grotte).
            if ctx.ecran_mort && ec.situation != Situation::Mort {
                if let Some((nouvelle, raison)) = eligible {
                    return Some(self.lancer(ctx, rm, nouvelle, raison, true));
                }
                return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, false, MotifMusique::EcranMort);
            }
            // 7b. Sous terre, rien d'autre que la grotte ne joue.
            if ctx.sous_terre && ec.situation != Situation::Grotte {
                if let Some((nouvelle, raison)) = eligible {
                    return Some(self.lancer(ctx, rm, nouvelle, raison, true));
                }
                return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::PassageSousTerre);
            }
            // 7c. Sortie de grotte vers la surface : remplacement immédiat si danger, sinon grâce 5 s
            //     puis arrêt en fondu suivi d'un silence.
            if !ctx.sous_terre && ec.situation == Situation::Grotte {
                if let Some((nouvelle, raison)) = eligible
                    && nouvelle.immediate()
                {
                    return Some(self.lancer(ctx, rm, nouvelle, raison, true));
                }
                let depuis = *self.fin_situation_depuis.get_or_insert(ctx.tic);
                if ctx.tic.saturating_sub(depuis) >= GRACE_FIN_SITUATION_TICS {
                    return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::RetourSurface);
                }
                return None;
            }
            // 7d. Une situation de priorité STRICTEMENT supérieure arrive -> remplacement avec fondu 3 s.
            if let Some(&(nouvelle, ref raison)) = eligible.as_ref()
                && nouvelle.index() < ec.situation.index()
            {
                return Some(self.lancer(ctx, rm, nouvelle, raison.clone(), true));
            }
            // 7e. Cas particulier : combat terminé -> « après le combat » remplace le combat.
            if ec.situation == Situation::Combat && !combat_actif {
                if let Some((nouvelle, raison)) = eligible
                    && nouvelle.immediate()
                {
                    return Some(self.lancer(ctx, rm, nouvelle, raison, true));
                }
                return self.arreter_si_en_cours(ctx.tic, rm, rm.fondu_s, true, MotifMusique::FinCombat);
            }
            // 7f. Danger ou écran de mort terminé -> arrêt en fondu (avec grâce 5 s sur
            //     hypothermie / hyperthermie pour éviter le yo-yo autour du seuil).
            if ec.situation.coupe_des_fin() && eligible.as_ref().map(|(s, _)| *s) != Some(ec.situation) {
                if let Some((nouvelle, raison)) = eligible
                    && nouvelle.immediate()
                {
                    return Some(self.lancer(ctx, rm, nouvelle, raison, true));
                }
                let besoin_grace = matches!(
                    ec.situation,
                    Situation::Hypothermie | Situation::Hyperthermie
                );
                if besoin_grace {
                    let depuis = *self.fin_situation_depuis.get_or_insert(ctx.tic);
                    if ctx.tic.saturating_sub(depuis) < GRACE_FIN_SITUATION_TICS {
                        return None;
                    }
                }
                return self.arreter_si_en_cours(
                    ctx.tic,
                    rm,
                    rm.fondu_s,
                    true,
                    MotifMusique::FinSituation(ec.situation),
                );
            }
            // La situation en cours est toujours valable : réinitialiser l'anti-rebond.
            self.fin_situation_depuis = None;
            // Sinon, le morceau en cours continue jusqu'à sa fin.
            return None;
        }

        // 8. Aucun morceau en cours : regarder si une situation peut démarrer.
        let (nouvelle, raison) = eligible?;

        // Respecter le silence de 1 à 3 minutes entre deux morceaux d'ambiance
        // (sauf situations immédiates : mort, hypothermie, hyperthermie, combat, après le combat).
        if !nouvelle.immediate() && self.en_silence(ctx.tic) {
            return None;
        }

        Some(self.lancer(ctx, rm, nouvelle, raison, false))
    }

    fn en_silence(&self, tic: u64) -> bool {
        self.silence_jusqua.is_some_and(|fin| tic < fin)
    }

    fn demarrer_silence(&mut self, tic: u64, rm: &ReglagesMusique) {
        let min_s = rm.silence_min_s.min(rm.silence_max_s);
        let max_s = rm.silence_max_s.max(rm.silence_min_s);
        let duree_s = if min_s == max_s {
            min_s
        } else {
            let span = u64::from(max_s - min_s) + 1;
            min_s + (self.hasard.suivant() % span) as u32
        };
        if duree_s > 0 {
            self.silence_jusqua = Some(tic.saturating_add(u64::from(duree_s) * TICS_PAR_SECONDE));
        } else {
            self.silence_jusqua = None;
        }
    }

    fn arreter_si_en_cours(
        &mut self,
        tic: u64,
        rm: &ReglagesMusique,
        fondu_s: f32,
        avec_silence: bool,
        raison: MotifMusique,
    ) -> Option<ActionMusique> {
        let _ec = self.en_cours.take()?;
        self.fin_situation_depuis = None;
        if avec_silence {
            self.demarrer_silence(tic, rm);
        }
        self.derniere_raison = raison.clone();
        Some(ActionMusique::Arreter {
            fondu_sortie_s: fondu_s.max(0.0),
            raison,
        })
    }

    fn lancer(
        &mut self,
        ctx: &ContexteMusique,
        rm: &ReglagesMusique,
        situation: Situation,
        raison: MotifMusique,
        remplace: bool,
    ) -> ActionMusique {
        let morceau = self.choisir_morceau(situation);
        // Marquer les situations « une fois ».
        match situation {
            Situation::Mort => self.mort_jouee = true,
            Situation::ApresCombat => self.apres_combat_jusqua = None,
            Situation::Aube => self.dernier_jour_aube = Some(jour_d_aube(ctx.jour, ctx.heure_solaire)),
            Situation::Crepuscule => self.dernier_jour_crepuscule = Some(ctx.jour),
            _ => {}
        }
        self.silence_jusqua = None;
        self.fin_situation_depuis = None;
        self.en_cours = Some(EnCours {
            situation,
            morceau,
            debut_tic: ctx.tic,
            raison: raison.clone(),
        });
        self.derniere_raison = raison.clone();
        let fondu_entree = if remplace {
            rm.fondu_s.max(0.0)
        } else {
            (rm.fondu_s * 0.5).clamp(0.0, 2.0)
        };
        let fondu_sortie = if remplace { rm.fondu_s.max(0.0) } else { 0.0 };
        ActionMusique::Jouer {
            situation,
            morceau,
            fondu_entree_s: fondu_entree,
            fondu_sortie_precedent_s: fondu_sortie,
            raison,
        }
    }

    /// Choisit un morceau au hasard dans `situation`, sans rejouer le dernier joué si plusieurs existent.
    fn choisir_morceau(&mut self, situation: Situation) -> &'static Morceau {
        let pistes = morceaux_de(situation);
        let n = pistes.len();
        debug_assert!(n > 0, "chaque situation du catalogue a au moins un morceau");
        let idx = if n <= 1 {
            0
        } else if let Some(precedent) = self.dernier_morceau[situation.index()]
            && precedent < n
        {
            let tirage = (self.hasard.suivant() as usize) % (n - 1);
            if tirage >= precedent { tirage + 1 } else { tirage }
        } else {
            (self.hasard.suivant() as usize) % n
        };
        self.dernier_morceau[situation.index()] = Some(idx);
        pistes[idx]
    }

    /// Renvoie la situation la plus prioritaire actuellement satisfaite et son motif structuré.
    fn situation_eligible(
        &mut self,
        ctx: &ContexteMusique,
        r: &Reglages,
        combat_actif: bool,
    ) -> Option<(Situation, MotifMusique)> {
        let rm = &r.musique;
        let active = |s: Situation| {
            rm.situation_active(s) && MORCEAUX.iter().any(|m| m.situation == s)
        };

        // Nether / End : même si un jour activés en config, aucune situation de surface (ni Grotte)
        // ne s'y applique hors danger corporel/combat/mort si l'opérateur lève le silence.
        let dimension_autre = matches!(ctx.famille, Famille::Nether | Famille::End);

        // Défaut à confirmer : sous terre dans l'Overworld, seule la grotte joue (rien d'autre ne
        // joue sous terre ; sur l'écran de mort, on coupe la grotte).
        if ctx.sous_terre && !dimension_autre {
            if !ctx.ecran_mort
                && rm.sous_terre
                && active(Situation::Grotte)
                && ctx.profondeur_surface.is_finite()
                && ctx.profondeur_surface >= rm.profondeur_grotte as f32
            {
                return Some((
                    Situation::Grotte,
                    MotifMusique::Grotte { profondeur: ctx.profondeur_surface, seuil: rm.profondeur_grotte },
                ));
            }
            return None;
        }

        // 1. Mort : à l'écran de mort, une fois.
        if ctx.ecran_mort {
            if !self.mort_jouee && active(Situation::Mort) {
                return Some((Situation::Mort, MotifMusique::EcranMort));
            }
            return None;
        }

        // 2. Hypothermie / Hyperthermie : seuils du corps déjà définis par le mod.
        if r.modules.temperature {
            if active(Situation::Hypothermie)
                && matches!(
                    ctx.etat_corps,
                    EtatCorps::Hypothermie | EtatCorps::HypothermieSevere | EtatCorps::MortFroid
                )
            {
                return Some((Situation::Hypothermie, MotifMusique::Corps(ctx.etat_corps)));
            }
            if active(Situation::Hyperthermie)
                && matches!(
                    ctx.etat_corps,
                    EtatCorps::Hyperthermie | EtatCorps::CoupDeChaleur | EtatCorps::MortChaud
                )
            {
                return Some((Situation::Hyperthermie, MotifMusique::Corps(ctx.etat_corps)));
            }
        }

        // 3. Combat.
        if combat_actif && active(Situation::Combat) {
            return Some((Situation::Combat, MotifMusique::CombatEnCours));
        }

        // 4. Après le combat (une fois à la sortie du combat, avant expiration).
        if self.apres_combat_jusqua.is_some_and(|fin| ctx.tic < fin)
            && active(Situation::ApresCombat)
        {
            return Some((Situation::ApresCombat, MotifMusique::SortieCombat));
        }

        if dimension_autre {
            return None;
        }

        let dehors = !ctx.abri;
        let a_decouvert = dehors && ctx.ciel_visible;
        let heure = if ctx.heure_solaire.is_finite() {
            ctx.heure_solaire.rem_euclid(24.0)
        } else {
            12.0
        };
        let de_jour = super::climat::de_jour(heure);
        let de_nuit = !de_jour;

        // 5. Blizzard : tempête de neige à découvert.
        if a_decouvert
            && ctx.neige
            && (ctx.orage || (ctx.vent_kmh.is_finite() && ctx.vent_kmh >= rm.vent_blizzard_kmh))
            && active(Situation::Blizzard)
        {
            let vent_kmh = if ctx.vent_kmh.is_finite() { ctx.vent_kmh.max(0.0) } else { 0.0 };
            return Some((Situation::Blizzard, MotifMusique::Blizzard { vent_kmh }));
        }

        // 6. Grand froid : température ressentie sous -10 °C pendant 30 s, dehors.
        if dehors
            && let Some(depuis) = self.grand_froid_depuis
            && ctx.tic.saturating_sub(depuis) >= u64::from(rm.duree_grand_froid_s) * TICS_PAR_SECONDE
            && active(Situation::GrandFroid)
        {
            return Some((
                Situation::GrandFroid,
                MotifMusique::GrandFroid {
                    t_res: ctx.t_res,
                    seuil: rm.seuil_grand_froid,
                    duree_s: rm.duree_grand_froid_s,
                },
            ));
        }

        // 7. Pays chauds : famille aride, tropicale ou savane, dehors, de jour.
        if dehors
            && de_jour
            && matches!(ctx.famille, Famille::Aride | Famille::Tropicale | Famille::Savane)
            && active(Situation::PaysChauds)
        {
            return Some((Situation::PaysChauds, MotifMusique::PaysChauds(ctx.famille)));
        }

        // 8. Jardinage : deux gestes en 30 s, continue 60 s après le dernier.
        if self.jardinage.actif(ctx.tic, rm.fenetre_jardinage_s) && active(Situation::Jardinage) {
            return Some((Situation::Jardinage, MotifMusique::Jardinage));
        }

        // 9. Bûcheronnage : deux bûches coupées en 30 s, continue 60 s après la dernière.
        if self.bucheronnage.actif(ctx.tic, rm.fenetre_bucheronnage_s) && active(Situation::Bucheronnage) {
            return Some((Situation::Bucheronnage, MotifMusique::Bucheronnage));
        }

        // 10. Veillée au feu : la nuit, près d'un feu de camp, immobile ou presque.
        let deplacement_5s = self.deplacement.distance_sur(ctx.tic, 5);
        if de_nuit
            && ctx.pres_feu_camp
            && deplacement_5s <= rm.deplacement_veillee_max
            && active(Situation::VeilleeAuFeu)
        {
            return Some((Situation::VeilleeAuFeu, MotifMusique::Veillee { deplacement: deplacement_5s }));
        }

        // 11. Grotte déjà traitée en amont (cas `ctx.sous_terre`).

        // 12. Aube : au lever du soleil, dehors, une fois par jour au plus.
        // `ctx.jour` bascule à 6 h 00 alors que la plage d'aube débute à 5 h 30 : `jour_d_aube`
        // rattache 5 h 30..6 h 00 au matin qui commence pour éviter une seconde aube à 6 h 05.
        let j_aube = jour_d_aube(ctx.jour, heure);
        if dehors
            && heure >= rm.aube_debut
            && heure < rm.aube_fin
            && self.dernier_jour_aube != Some(j_aube)
            && active(Situation::Aube)
        {
            return Some((Situation::Aube, MotifMusique::Aube { jour: j_aube.saturating_add(1) }));
        }

        // 13. Crépuscule : au coucher du soleil, dehors, une fois par jour au plus.
        if dehors
            && heure >= rm.crepuscule_debut
            && heure < rm.crepuscule_fin
            && self.dernier_jour_crepuscule != Some(ctx.jour)
            && active(Situation::Crepuscule)
        {
            return Some((Situation::Crepuscule, MotifMusique::Crepuscule { jour: ctx.jour.saturating_add(1) }));
        }

        // 14. Nuit dehors : la nuit, à découvert.
        if a_decouvert && de_nuit && active(Situation::NuitDehors) {
            return Some((Situation::NuitDehors, MotifMusique::NuitDehors));
        }

        // 15. Balade : dehors, en surface, de jour, au moins 30 blocs parcourus dans la dernière minute.
        let dist = self.deplacement.distance_sur(ctx.tic, rm.fenetre_balade_s);
        if dehors && de_jour && dist >= rm.distance_balade && active(Situation::Balade) {
            return Some((
                Situation::Balade,
                MotifMusique::Balade { dist, fenetre_s: rm.fenetre_balade_s },
            ));
        }

        None
    }
}

/// Formate un flottant à une décimale avec la virgule française.
fn decimal_fr(v: f32) -> String {
    let x = if v.is_finite() { v } else { 0.0 };
    format!("{x:.1}").replace('.', ",")
}

/// Rattache le début de l'aube (avant 6 h 00, où `ctx.jour` n'a pas encore basculé) au jour qui
/// se lève, afin qu'un même matin ne joue jamais deux fois la musique d'aube.
fn jour_d_aube(jour: i64, heure_solaire: f32) -> i64 {
    let h = if heure_solaire.is_finite() {
        heure_solaire.rem_euclid(24.0)
    } else {
        12.0
    };
    if h < 6.0 {
        jour.saturating_add(1)
    } else {
        jour
    }
}

/// Indique si un nom de bloc correspond à une bûche abattue (bûcheronnage).
/// Exclut les tiges de citrouille/melon et les pieds de champignon (`*_stem` non ligneux).
pub fn est_buche(nom_bloc: &str) -> bool {
    let court = nom_bloc.rsplit(':').next().unwrap_or(nom_bloc);
    court.ends_with("_log")
        || matches!(
            court,
            "crimson_stem" | "warped_stem" | "stripped_crimson_stem" | "stripped_warped_stem"
        )
}

/// Indique si un nom de bloc correspond à une culture récoltable (jardinage).
pub fn est_bloc_culture(nom_bloc: &str) -> bool {
    let court = nom_bloc.rsplit(':').next().unwrap_or(nom_bloc);
    if matches!(
        court,
        "pumpkin"
            | "melon"
            | "pumpkin_stem"
            | "melon_stem"
            | "attached_pumpkin_stem"
            | "attached_melon_stem"
    ) {
        return true;
    }
    if court == "cactus" {
        return false;
    }
    super::cultures::plage(nom_bloc).is_some_and(|p| !p.cave || court == "nether_wart")
}

/// Indique si un clic droit avec `nom_objet` sur le bloc `nom_bloc` correspond à un vrai semis
/// (évite qu'un joueur qui mange une carotte en regardant l'herbe déclenche le jardinage).
pub fn est_semis_valide(nom_objet: &str, nom_bloc: &str) -> bool {
    let obj = nom_objet.rsplit(':').next().unwrap_or(nom_objet);
    let bloc = nom_bloc.rsplit(':').next().unwrap_or(nom_bloc);
    if obj.ends_with("_seeds") || matches!(obj, "carrot" | "potato" | "pitcher_pod") {
        return matches!(bloc, "farmland" | "mulched_farmland");
    }
    match obj {
        "sweet_berries" => matches!(
            bloc,
            "dirt"
                | "grass_block"
                | "podzol"
                | "coarse_dirt"
                | "rooted_dirt"
                | "moss_block"
                | "farmland"
                | "mulched_farmland"
        ),
        "sugar_cane" => matches!(
            bloc,
            "sand" | "red_sand" | "dirt" | "grass_block" | "podzol" | "coarse_dirt" | "mud"
        ),
        "nether_wart" => bloc == "soul_sand",
        "cocoa_beans" => matches!(
            bloc,
            "jungle_log" | "stripped_jungle_log" | "jungle_wood" | "stripped_jungle_wood"
        ),
        _ => false,
    }
}

/// Indique si un clic droit avec `nom_objet` sur `nom_bloc` correspond à un labourage à la houe.
pub fn est_labourage_valide(nom_objet: &str, nom_bloc: &str) -> bool {
    let obj = nom_objet.rsplit(':').next().unwrap_or(nom_objet);
    let bloc = nom_bloc.rsplit(':').next().unwrap_or(nom_bloc);
    obj.ends_with("_hoe")
        && matches!(
            bloc,
            "dirt" | "grass_block" | "dirt_path" | "coarse_dirt" | "rooted_dirt"
        )
}

/// Vrai si l'état texte d'un `minecraft:sweet_berry_bush` porte des baies récoltables (`age >= 2`).
pub fn buisson_baies_mur(etat_bloc: &str) -> bool {
    etat_bloc.contains("age=2") || etat_bloc.contains("age=3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reglages() -> Reglages {
        Reglages::default()
    }

    fn marcher(lecteur: &mut LecteurMusique, ctx: &mut ContexteMusique, r: &Reglages, blocs: u32) -> Option<ActionMusique> {
        let mut derniere = None;
        for _ in 0..blocs {
            // 1 bloc par seconde = 0,05 bloc par tic sur 20 tics.
            for _ in 0..TICS_PAR_SECONDE {
                ctx.tic += 1;
                ctx.position_xz[0] += 0.05;
                if let Some(a) = lecteur.avancer(ctx, r, false) {
                    derniere = Some(a);
                }
            }
        }
        derniere
    }

    #[test]
    fn le_catalogue_compte_vingt_six_morceaux_et_seize_situations() {
        assert_eq!(Situation::TOUTES.len(), 16);
        assert_eq!(MORCEAUX.len(), 26);
        for (i, s) in Situation::TOUTES.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(Situation::depuis_cle(s.cle()), Some(*s));
            assert!(!morceaux_de(*s).is_empty(), "{s:?} n'a aucun morceau");
        }
    }

    #[test]
    fn les_priorites_s_appliquent_dans_l_ordre() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(42);
        let mut ctx = ContexteMusique {
            famille: Famille::Aride,
            heure_solaire: 12.0,
            ..ContexteMusique::default()
        };
        // Pays chauds part tout de suite avec un court fondu d'entrée (pas de sortie précédente).
        let a = lecteur.avancer(&ctx, &r, false);
        assert!(matches!(
            a,
            Some(ActionMusique::Jouer {
                situation: Situation::PaysChauds,
                fondu_entree_s,
                fondu_sortie_precedent_s,
                ..
            }) if (fondu_entree_s - 1.5).abs() < 1e-4 && fondu_sortie_precedent_s == 0.0
        ));

        // Un combat démarre : remplace Pays chauds avec fondu de 3 s.
        ctx.tic += 20;
        lecteur.signaler_combat(ctx.tic, &r.musique);
        let a = lecteur.avancer(&ctx, &r, false);
        assert!(matches!(
            a,
            Some(ActionMusique::Jouer {
                situation: Situation::Combat,
                fondu_entree_s,
                fondu_sortie_precedent_s,
                ..
            }) if (fondu_entree_s - 3.0).abs() < 1e-4 && (fondu_sortie_precedent_s - 3.0).abs() < 1e-4
        ));

        // L'hyperthermie passe devant le combat.
        ctx.tic += 20;
        ctx.etat_corps = EtatCorps::Hyperthermie;
        let a = lecteur.avancer(&ctx, &r, false);
        assert!(matches!(a, Some(ActionMusique::Jouer { situation: Situation::Hyperthermie, .. })));

        // La mort passe devant l'hyperthermie et ne joue qu'une fois.
        ctx.tic += 20;
        ctx.ecran_mort = true;
        let a = lecteur.avancer(&ctx, &r, false);
        assert!(matches!(a, Some(ActionMusique::Jouer { situation: Situation::Mort, .. })));
        ctx.tic += 20;
        assert!(lecteur.avancer(&ctx, &r, true).is_none(), "mort terminée ne relance pas");
        ctx.tic += 20;
        assert!(lecteur.avancer(&ctx, &r, false).is_none(), "mort ne relance pas tant qu'on reste sur l'écran");
    }

    #[test]
    fn la_sortie_de_combat_lance_apres_combat_une_fois() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(7);
        let mut ctx = ContexteMusique::default();
        lecteur.signaler_combat(ctx.tic, &r.musique);
        assert!(matches!(
            lecteur.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Combat, .. })
        ));
        // Pendant 9,5 s, on reste en combat.
        ctx.tic += 9 * TICS_PAR_SECONDE + 10;
        assert!(lecteur.avancer(&ctx, &r, false).is_none());
        // À 10 s : le combat s'arrête et « après le combat » part tout de suite avec fondu 3 s.
        ctx.tic += 10;
        let a = lecteur.avancer(&ctx, &r, false);
        assert!(matches!(
            a,
            Some(ActionMusique::Jouer { situation: Situation::ApresCombat, fondu_entree_s, .. }) if (fondu_entree_s - 3.0).abs() < 1e-4
        ));
        // Une fois fini, « après le combat » ne se relance pas.
        ctx.tic += 20 * TICS_PAR_SECONDE;
        assert!(lecteur.avancer(&ctx, &r, true).is_none());
        ctx.tic += 1;
        assert!(lecteur.avancer(&ctx, &r, false).is_none());
    }

    #[test]
    fn rotation_au_hasard_sans_repeter_le_dernier_morceau() {
        let mut r = reglages();
        r.musique.silence_min_s = 0;
        r.musique.silence_max_s = 0;
        let mut lecteur = LecteurMusique::new(12345);
        let mut ctx = ContexteMusique {
            famille: Famille::Aride,
            heure_solaire: 12.0,
            ..ContexteMusique::default()
        };
        let mut precedent = None;
        for i in 0..30 {
            let piste_terminee = i > 0;
            if let Some(ActionMusique::Jouer { morceau, .. }) = lecteur.avancer(&ctx, &r, piste_terminee) {
                if let Some(p) = precedent {
                    assert_ne!(morceau.slug, p, "répétition du même morceau à deux tours de suite");
                }
                precedent = Some(morceau.slug);
            } else {
                panic!("un morceau pays chauds devait partir au tour {i}");
            }
            ctx.tic += 10;
        }
    }

    #[test]
    fn silence_entre_deux_ambiances_mais_combat_part_tout_de_suite() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(99);
        let mut ctx = ContexteMusique {
            famille: Famille::Aride,
            heure_solaire: 12.0,
            ..ContexteMusique::default()
        };
        // Premier morceau d'ambiance.
        assert!(matches!(
            lecteur.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::PaysChauds, .. })
        ));
        // Il se termine -> un silence entre 60 et 180 s commence.
        ctx.tic += 100;
        assert!(lecteur.avancer(&ctx, &r, true).is_none());
        let restant = lecteur.etat(ctx.tic, &r.musique).silence_restant_s;
        assert!((60..=180).contains(&restant), "silence hors 1..3 min : {restant} s");

        // Pendant le silence (30 s plus tard), Pays chauds ne repart pas.
        ctx.tic += 30 * TICS_PAR_SECONDE;
        assert!(lecteur.avancer(&ctx, &r, false).is_none());

        // Mais un combat part tout de suite malgré le silence !
        lecteur.signaler_combat(ctx.tic, &r.musique);
        assert!(matches!(
            lecteur.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Combat, .. })
        ));
    }

    #[test]
    fn nether_et_end_restent_silencieux_par_defaut() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(1);
        for famille in [Famille::Nether, Famille::End] {
            let ctx = ContexteMusique {
                famille,
                etat_corps: EtatCorps::Hyperthermie,
                ecran_mort: true,
                ..ContexteMusique::default()
            };
            lecteur.signaler_combat(ctx.tic, &r.musique);
            assert!(lecteur.avancer(&ctx, &r, false).is_none(), "{famille:?} doit rester muet");
        }
        // Entrer dans le Nether coupe une musique en cours en fondu.
        let mut ctx = ContexteMusique { famille: Famille::Aride, ..ContexteMusique::default() };
        assert!(lecteur.avancer(&ctx, &r, false).is_some());
        ctx.tic += 20;
        ctx.famille = Famille::Nether;
        assert!(matches!(lecteur.avancer(&ctx, &r, false), Some(ActionMusique::Arreter { .. })));
    }

    #[test]
    fn sous_terre_seule_la_grotte_joue_par_defaut() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(5);
        // Sous terre mais trop près de la surface (8 blocs) : rien.
        let mut ctx = ContexteMusique {
            sous_terre: true,
            profondeur_surface: 8.0,
            etat_corps: EtatCorps::Hypothermie,
            ..ContexteMusique::default()
        };
        lecteur.signaler_combat(ctx.tic, &r.musique);
        assert!(lecteur.avancer(&ctx, &r, false).is_none(), "rien d'autre ne joue sous terre");

        // Plus profond (20 blocs) : la grotte part.
        ctx.tic += 20;
        ctx.profondeur_surface = 20.0;
        assert!(matches!(
            lecteur.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Grotte, .. })
        ));

        // Si le réglage `sous_terre` est coupé : la grotte s'arrête.
        let mut coupe = r.clone();
        coupe.musique.sous_terre = false;
        ctx.tic += 20;
        assert!(matches!(lecteur.avancer(&ctx, &coupe, false), Some(ActionMusique::Arreter { .. })));
    }

    #[test]
    fn hors_ecran_choisit_la_musique_et_termine_a_sa_duree() {
        let r = reglages();
        let mut lecteur = LecteurMusique::new(11);
        let mut ctx = ContexteMusique {
            famille: Famille::Aride,
            hors_ecran: true,
            ..ContexteMusique::default()
        };
        let a = lecteur.avancer(&ctx, &r, false);
        let duree = match a {
            Some(ActionMusique::Jouer { situation: Situation::PaysChauds, morceau, .. }) => morceau.duree_s,
            autre => panic!("attendu PaysChauds hors écran, eu {autre:?}"),
        };
        assert!(lecteur.etat(ctx.tic, &r.musique).hors_ecran);
        assert!(lecteur.joue());
        // Une fois la durée écoulée, le lecteur clôt le morceau et passe en silence.
        ctx.tic += u64::from(duree) * TICS_PAR_SECONDE;
        assert!(lecteur.avancer(&ctx, &r, false).is_none());
        assert!(!lecteur.joue());
        assert!(lecteur.etat(ctx.tic, &r.musique).silence_restant_s >= 60);
    }

    #[test]
    fn jardinage_bucheronnage_grand_froid_blizzard_veillee_aube_crepuscule_nuit_balade() {
        let mut r = reglages();
        r.musique.silence_min_s = 0;
        r.musique.silence_max_s = 0;

        // Grand froid : 30 s sous -10 °C dehors.
        let mut l = LecteurMusique::new(1);
        let mut ctx = ContexteMusique { t_res: -12.0, ..ContexteMusique::default() };
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 29 * TICS_PAR_SECONDE;
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += TICS_PAR_SECONDE;
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::GrandFroid, .. })));

        // Blizzard : neige + vent fort à découvert.
        ctx.tic += 20;
        ctx.neige = true;
        ctx.vent_kmh = 40.0;
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Blizzard, .. })));

        // Jardinage : 2 gestes en 30 s, continue 60 s.
        let mut l = LecteurMusique::new(2);
        let mut ctx = ContexteMusique::default();
        l.signaler_jardinage(ctx.tic, 1, &r.musique);
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 10 * TICS_PAR_SECONDE;
        l.signaler_jardinage(ctx.tic, 1, &r.musique);
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Jardinage, .. })));

        // Bûcheronnage : 2 bûches en 30 s.
        let mut l = LecteurMusique::new(3);
        let ctx = ContexteMusique::default();
        l.signaler_bucheronnage(ctx.tic, 2, &r.musique);
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Bucheronnage, .. })));

        // Veillée au feu : la nuit, près d'un feu de camp, immobile.
        let mut l = LecteurMusique::new(4);
        let ctx = ContexteMusique { heure_solaire: 22.0, pres_feu_camp: true, ..ContexteMusique::default() };
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::VeilleeAuFeu, .. })));

        // Aube : une fois par jour au plus.
        let mut l = LecteurMusique::new(5);
        let mut ctx = ContexteMusique { jour: 3, heure_solaire: 6.0, ..ContexteMusique::default() };
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Aube, .. })));
        ctx.tic += 20;
        assert!(l.avancer(&ctx, &r, true).is_none());
        ctx.tic += 20;
        assert!(l.avancer(&ctx, &r, false).is_none(), "pas d'aube une deuxième fois le même jour");
        ctx.jour = 4;
        ctx.tic += 20;
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Aube, .. })));

        // Crépuscule puis nuit dehors (avec silence normal, nuit dehors attend le silence ; ici silence = 0).
        let mut l = LecteurMusique::new(6);
        let mut ctx = ContexteMusique { jour: 1, heure_solaire: 18.0, ..ContexteMusique::default() };
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Jouer { situation: Situation::Crepuscule, .. })));
        ctx.tic += 20;
        ctx.heure_solaire = 22.0;
        assert!(matches!(l.avancer(&ctx, &r, true), Some(ActionMusique::Jouer { situation: Situation::NuitDehors, .. })));

        // Balade : 30 blocs en 1 min, dehors de jour.
        let mut l = LecteurMusique::new(7);
        let mut ctx = ContexteMusique { heure_solaire: 12.0, ..ContexteMusique::default() };
        assert!(marcher(&mut l, &mut ctx, &r, 20).is_none());
        assert!(matches!(
            marcher(&mut l, &mut ctx, &r, 12),
            Some(ActionMusique::Jouer { situation: Situation::Balade, .. })
        ));
    }

    #[test]
    fn interrupteurs_de_configuration_coupent_proprement() {
        let mut r = reglages();
        r.musique.definir_situation(Situation::PaysChauds, false);
        let mut l = LecteurMusique::new(8);
        let ctx = ContexteMusique { famille: Famille::Aride, ..ContexteMusique::default() };
        assert!(l.avancer(&ctx, &r, false).is_none());

        // Interrupteur général coupé : arrête un morceau en cours.
        r.musique.definir_situation(Situation::PaysChauds, true);
        assert!(l.avancer(&ctx, &r, false).is_some());
        r.musique.actif = false;
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Arreter { .. })));
    }

    #[test]
    fn pause_nan_et_teleportation_restent_surs() {
        let r = reglages();
        let mut l = LecteurMusique::new(19);
        // Pause : aucune musique ne démarre.
        let mut ctx = ContexteMusique {
            famille: Famille::Aride,
            en_pause: true,
            ..ContexteMusique::default()
        };
        assert!(l.avancer(&ctx, &r, false).is_none());

        // Valeurs NaN/Inf : aucun plantage, aucun déclenchement fantôme.
        ctx.en_pause = false;
        ctx.famille = Famille::Temperee;
        ctx.heure_solaire = f32::NAN;
        ctx.vent_kmh = f32::INFINITY;
        ctx.t_res = f32::NEG_INFINITY;
        ctx.profondeur_surface = f32::NAN;
        ctx.position_xz = [f64::NAN, f64::INFINITY];
        ctx.neige = true;
        assert!(l.avancer(&ctx, &r, false).is_none());

        // Téléportation de 500 blocs en un tic : ne déclenche pas la balade.
        ctx = ContexteMusique { heure_solaire: 12.0, ..ContexteMusique::default() };
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 1;
        ctx.position_xz = [500.0, 0.0];
        assert!(l.avancer(&ctx, &r, false).is_none());
        assert!(l.etat(ctx.tic, &r.musique).distance_balade < 1.0);
    }

    #[test]
    fn la_mort_annule_le_combat_et_empeche_apres_combat_a_la_reapparition() {
        let r = reglages();
        let mut l = LecteurMusique::new(23);
        let mut ctx = ContexteMusique::default();
        l.signaler_combat(ctx.tic, &r.musique);
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Combat, .. })
        ));
        // Le joueur meurt pendant le combat.
        ctx.tic += 20;
        ctx.ecran_mort = true;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Mort, .. })
        ));
        // Le joueur réapparaît : l'écran de mort se ferme, ni Combat ni Après-combat ne partent.
        ctx.tic += 15 * TICS_PAR_SECONDE;
        ctx.ecran_mort = false;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Arreter { .. })
        ));
        ctx.tic += 20;
        assert!(l.avancer(&ctx, &r, false).is_none());
    }

    #[test]
    fn hypothermie_et_grotte_s_arretent_quand_la_situation_cesse() {
        let r = reglages();
        let mut l = LecteurMusique::new(29);
        let mut ctx = ContexteMusique {
            etat_corps: EtatCorps::Hypothermie,
            famille: Famille::Aride,
            ..ContexteMusique::default()
        };
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Hypothermie, .. })
        ));
        // Brève oscillation de 2 s : grâce anti-rebond, le morceau ne coupe pas.
        ctx.tic += 20;
        ctx.etat_corps = EtatCorps::Normal;
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 2 * TICS_PAR_SECONDE;
        assert!(l.avancer(&ctx, &r, false).is_none());
        // Au bout de 5 s hors danger : arrêt en fondu + silence (PaysChauds ne claque pas 50 ms après).
        ctx.tic += 3 * TICS_PAR_SECONDE;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Arreter { .. })
        ));
        ctx.tic += 1;
        assert!(l.avancer(&ctx, &r, false).is_none(), "un silence doit suivre l'arrêt forcé");
        assert!(l.etat(ctx.tic, &r.musique).silence_restant_s >= 60);

        // Grotte : remonter à la surface arrête la grotte en fondu après la grâce de 5 s, puis silence.
        let mut l2 = LecteurMusique::new(31);
        let mut ctx2 = ContexteMusique {
            sous_terre: true,
            profondeur_surface: 24.0,
            famille: Famille::Aride,
            ..ContexteMusique::default()
        };
        assert!(matches!(
            l2.avancer(&ctx2, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Grotte, .. })
        ));
        ctx2.tic += 20;
        ctx2.sous_terre = false;
        ctx2.profondeur_surface = 0.0;
        assert!(l2.avancer(&ctx2, &r, false).is_none());
        ctx2.tic += 5 * TICS_PAR_SECONDE;
        assert!(matches!(
            l2.avancer(&ctx2, &r, false),
            Some(ActionMusique::Arreter { .. })
        ));
        ctx2.tic += 1;
        assert!(l2.avancer(&ctx2, &r, false).is_none());
        assert!(l2.etat(ctx2.tic, &r.musique).silence_restant_s >= 60);
    }

    #[test]
    fn classement_des_blocs_et_semences() {
        assert!(est_buche("minecraft:oak_log"));
        assert!(est_buche("minecraft:crimson_stem"));
        assert!(est_buche("minecraft:stripped_warped_stem"));
        assert!(!est_buche("minecraft:oak_planks"));
        assert!(!est_buche("minecraft:pumpkin_stem"));
        assert!(!est_buche("minecraft:attached_melon_stem"));
        assert!(!est_buche("minecraft:mushroom_stem"));

        assert!(est_bloc_culture("minecraft:wheat"));
        assert!(est_bloc_culture("minecraft:pumpkin"));
        assert!(est_bloc_culture("minecraft:pumpkin_stem"));
        assert!(est_bloc_culture("minecraft:nether_wart"));
        assert!(!est_bloc_culture("minecraft:farmland"));
        assert!(!est_bloc_culture("minecraft:moss_block"));
        assert!(!est_bloc_culture("minecraft:stone"));

        assert!(est_semis_valide("minecraft:wheat_seeds", "minecraft:farmland"));
        assert!(est_semis_valide("minecraft:carrot", "realistic_survival:mulched_farmland"));
        assert!(!est_semis_valide("minecraft:carrot", "minecraft:grass_block"));
        assert!(!est_semis_valide("minecraft:wheat_seeds", "minecraft:dirt"));
        assert!(est_semis_valide("minecraft:cocoa_beans", "minecraft:jungle_log"));
        assert!(!est_semis_valide("minecraft:cocoa_beans", "minecraft:oak_log"));
        assert!(!est_semis_valide("minecraft:diamond_sword", "minecraft:farmland"));

        assert!(buisson_baies_mur("minecraft:sweet_berry_bush[age=2]"));
        assert!(buisson_baies_mur("minecraft:sweet_berry_bush[age=3]"));
        assert!(!buisson_baies_mur("minecraft:sweet_berry_bush[age=0]"));
        assert!(!buisson_baies_mur("minecraft:sweet_berry_bush[age=1]"));

        assert!(est_labourage_valide("minecraft:iron_hoe", "minecraft:grass_block"));
        assert!(est_labourage_valide("minecraft:wooden_hoe", "minecraft:dirt"));
        assert!(!est_labourage_valide("minecraft:iron_hoe", "minecraft:stone"));
        assert!(!est_labourage_valide("minecraft:iron_pickaxe", "minecraft:dirt"));
    }

    #[test]
    fn fin_de_piste_pendant_la_pause_ne_bloque_pas_le_lecteur() {
        let mut r = reglages();
        r.musique.silence_min_s = 0;
        r.musique.silence_max_s = 0;
        let mut l = LecteurMusique::new(37);
        let mut ctx = ContexteMusique { famille: Famille::Aride, ..ContexteMusique::default() };
        assert!(l.avancer(&ctx, &r, false).is_some());
        assert!(l.joue());

        // Le morceau finit pendant la pause : il se clôt sans démarrer de suite.
        ctx.en_pause = true;
        assert!(l.avancer(&ctx, &r, true).is_none());
        assert!(!l.joue(), "la fin de piste en pause ne doit pas laisser le lecteur figé");

        // À la reprise du jeu, un nouveau morceau peut repartir.
        ctx.en_pause = false;
        ctx.tic += 20;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::PaysChauds, .. })
        ));
    }

    #[test]
    fn volume_zero_coupe_et_repart_a_chaud_et_garde_fou_debloque() {
        let mut r = reglages();
        r.musique.volume = 0.0;
        let mut l = LecteurMusique::new(41);
        let mut ctx = ContexteMusique { famille: Famille::Aride, ..ContexteMusique::default() };
        // À volume 0 hors --offscreen, rien ne démarre (ne bloque pas la musique vanilla).
        assert!(l.avancer(&ctx, &r, false).is_none());
        assert!(!l.joue());

        // Remonter le volume à chaud démarre aussitôt.
        r.musique.volume = 0.7;
        ctx.tic += 20;
        let duree = match l.avancer(&ctx, &r, false) {
            Some(ActionMusique::Jouer { morceau, .. }) => morceau.duree_s,
            autre => panic!("attendu démarrage à chaud, eu {autre:?}"),
        };
        assert!(l.joue());

        // Baisser le volume à 0 à chaud coupe proprement.
        r.musique.volume = 0.0;
        ctx.tic += 20;
        assert!(matches!(l.avancer(&ctx, &r, false), Some(ActionMusique::Arreter { .. })));
        assert!(!l.joue());

        // Remonter le volume et laisser dépasser durée + 30 s sans signal audio -> le garde-fou libère.
        r.musique.volume = 0.7;
        ctx.tic += 20;
        assert!(l.avancer(&ctx, &r, false).is_some());
        ctx.tic += u64::from(duree + 31) * TICS_PAR_SECONDE;
        assert!(l.avancer(&ctx, &r, false).is_none());
        assert!(!l.joue(), "le garde-fou de durée doit libérer un morceau coincé");
    }

    #[test]
    fn apres_combat_expire_et_ne_s_arme_pas_sous_terre_ni_nether() {
        let r = reglages();
        // Combat terminé sous terre : « après le combat » ne s'arme pas en remontant plus tard.
        let mut l = LecteurMusique::new(43);
        let mut ctx = ContexteMusique {
            sous_terre: true,
            profondeur_surface: 8.0,
            ..ContexteMusique::default()
        };
        l.signaler_combat(ctx.tic, &r.musique);
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 15 * TICS_PAR_SECONDE;
        assert!(l.avancer(&ctx, &r, false).is_none());
        ctx.tic += 60 * TICS_PAR_SECONDE;
        ctx.sous_terre = false;
        assert!(l.avancer(&ctx, &r, false).is_none(), "pas d'après-combat tardif en sortant de mine");

        // Combat fini pendant une hypothermie longue : « après le combat » expire après 5 s.
        let mut l2 = LecteurMusique::new(47);
        let mut ctx2 = ContexteMusique {
            etat_corps: EtatCorps::Hypothermie,
            ..ContexteMusique::default()
        };
        l2.signaler_combat(ctx2.tic, &r.musique);
        assert!(matches!(
            l2.avancer(&ctx2, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Hypothermie, .. })
        ));
        ctx2.tic += 11 * TICS_PAR_SECONDE;
        assert!(l2.avancer(&ctx2, &r, false).is_none());
        // 10 s après la fin du combat, l'hypothermie cesse -> pas d'après-combat périmé.
        ctx2.tic += 10 * TICS_PAR_SECONDE;
        ctx2.etat_corps = EtatCorps::Normal;
        assert!(l2.avancer(&ctx2, &r, false).is_none());
        ctx2.tic += 5 * TICS_PAR_SECONDE;
        assert!(matches!(
            l2.avancer(&ctx2, &r, false),
            Some(ActionMusique::Arreter { .. })
        ));
    }

    #[test]
    fn mort_sous_terre_coupe_grotte_et_nether_ne_joue_pas_grotte() {
        let mut r = reglages();
        // Mort dans une grotte : coupe Grotte immédiatement au lieu de la laisser tourner.
        let mut l = LecteurMusique::new(53);
        let mut ctx = ContexteMusique {
            sous_terre: true,
            profondeur_surface: 24.0,
            ..ContexteMusique::default()
        };
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Grotte, .. })
        ));
        ctx.tic += 20;
        ctx.ecran_mort = true;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Arreter { .. })
        ));

        // Nether autorisé en config : le plafond du Nether ne doit pas déclencher Grotte.
        r.musique.nether = true;
        let mut l2 = LecteurMusique::new(59);
        let ctx2 = ContexteMusique {
            famille: Famille::Nether,
            sous_terre: true,
            profondeur_surface: 40.0,
            ..ContexteMusique::default()
        };
        assert!(l2.avancer(&ctx2, &r, false).is_none());
    }

    #[test]
    fn l_aube_ne_repart_pas_a_six_heures_le_meme_matin() {
        let mut r = reglages();
        r.musique.silence_min_s = 0;
        r.musique.silence_max_s = 0;
        let mut l = LecteurMusique::new(61);
        // 5 h 45 (jour 3 avant bascule) : l'aube démarre.
        let mut ctx = ContexteMusique { jour: 3, heure_solaire: 5.75, ..ContexteMusique::default() };
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Aube, .. })
        ));
        // 6 h 15 (jour 4 après bascule) : le morceau finit -> pas de seconde aube ce matin.
        ctx.tic += 20;
        ctx.jour = 4;
        ctx.heure_solaire = 6.25;
        assert!(l.avancer(&ctx, &r, true).is_none());
        ctx.tic += 20;
        assert!(l.avancer(&ctx, &r, false).is_none());
        // Le lendemain matin (jour 5 à 6 h 05) : l'aube peut rejouer.
        ctx.jour = 5;
        ctx.heure_solaire = 6.08;
        ctx.tic += 20;
        assert!(matches!(
            l.avancer(&ctx, &r, false),
            Some(ActionMusique::Jouer { situation: Situation::Aube, .. })
        ));
    }
}
