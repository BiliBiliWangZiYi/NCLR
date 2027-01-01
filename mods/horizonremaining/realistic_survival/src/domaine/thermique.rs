//! La chaleur bloc par bloc autour du joueur (§8.5 de la conception, ADR 0005).
//!
//! Une zone garde une température par bloc. Les blocs pleins échangent la chaleur avec leurs six
//! voisins au travers de leur résistance ; l'air d'une pièce close forme un seul volume bien mélangé ;
//! l'air qui touche le bord de la zone est le dehors, à température imposée. Le soleil tombe à la
//! verticale et chauffe le premier bloc opaque selon sa couleur. Chaque pas est implicite et local :
//! la nouvelle température d'une case est une moyenne pondérée, à poids positifs, de l'ancienne et de
//! ses voisines ; elle ne peut donc ni osciller ni diverger, quels que soient les blocs.

use std::collections::{HashMap, VecDeque};

use super::air::{self as qualite, Bilan, Souffle};
use super::climat::{self, Environnement, SourceVue};
use super::meteo::MeteoJour;
use super::reglages::Reglages;
use super::saisons::{Date, Famille as Climat};

/// Une seconde de jeu vaut 72 secondes réelles : la journée de 20 minutes en dure 24 h.
pub const SECONDES_REELLES_PAR_SECONDE: f32 = 72.0;
/// Puissance rendue par le corps du joueur, dans la pièce où il se tient.
pub const PUISSANCE_CORPS: f32 = 100.0;
/// Résistance de contact entre un mur et l'air calme d'une pièce (m²·K/W).
const R_INTERIEUR: f32 = 0.125;
/// Résistance vers le sol profond, sous le fond de la zone.
const R_SOL: f32 = 1.0;
/// Résistance la plus faible entre deux blocs pleins voisins (m²·K/W) : un plancher de sûreté
/// égal à `Famille::Metal.resistance()` pour éviter toute conductance infinie sans altérer le
/// contact métal–métal (revue « frigo » B1, contre-revue FR-m2).
const R_FACE_MIN: f32 = 0.02;
/// Part de la chaleur absorbée qui fait fondre une glace quand ce qui l'entoure est sous 0 °C. À 0,
/// la règle du 14/12/2026 : une glace bleue à -8 °C dans un air à -5 °C ne fond pas ; à 1, elle
/// fondrait de toute la chaleur reçue. Réglable, à trancher par Kolann (revue « frigo »).
const FONTE_SOUS_ZERO: f32 = 0.0;
/// Capacité d'un bloc d'air (J/K).
const C_AIR: f32 = 1200.0;
/// Une pièce ouverte sur le dehors y mêle son air en une dizaine de secondes de jeu (constante de temps).
const MELANGE_DEHORS: f32 = 10.0;
/// Relaxation de la mise à l'équilibre (Gauss-Seidel sur-relaxé).
const OMEGA: f32 = 1.6;
const AUCUNE: u32 = u32::MAX;

/// Famille thermique d'un bloc plein.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Famille {
    Laine,
    MousseFoin,
    Neige,
    Bois,
    Sable,
    Terre,
    Brique,
    Pierre,
    Verre,
    Metal,
    Eau,
    Glace,
    Lave,
}

impl Famille {
    /// Résistance d'un bloc d'un mètre, en m²·K/W : valeurs de jeu, proches d'un mur réel de cette
    /// matière (un bloc de laine isole comme un mur bien isolé, pas comme un mètre de laine).
    pub fn resistance(self) -> f32 {
        match self {
            Famille::Laine => 3.0,
            Famille::MousseFoin => 1.5,
            // La neige tassée isole autant que la laine : c'est ce qui fait tenir un igloo.
            Famille::Neige => 3.0,
            Famille::Bois => 1.0,
            Famille::Sable => 0.8,
            Famille::Terre => 0.6,
            Famille::Brique => 0.5,
            Famille::Pierre => 0.4,
            Famille::Verre => 0.2,
            Famille::Metal => 0.02,
            Famille::Eau => 0.3,
            Famille::Glace => 0.5,
            Famille::Lave => 0.3,
        }
    }

    /// Capacité d'un bloc, en J/K, ramenée à une couche d'environ 25 cm : un mur de pierre se chauffe
    /// à cœur en une journée de jeu, un mur de laine en une demi-journée.
    pub fn capacite(self) -> f32 {
        match self {
            Famille::Laine => 40e3,
            Famille::MousseFoin => 60e3,
            Famille::Neige => 150e3,
            Famille::Bois => 150e3,
            Famille::Sable => 400e3,
            Famille::Terre => 600e3,
            Famille::Brique => 400e3,
            Famille::Pierre => 500e3,
            Famille::Verre => 150e3,
            Famille::Metal => 800e3,
            Famille::Eau => 1.0e6,
            Famille::Glace => 450e3,
            Famille::Lave => 500e3,
        }
    }

    /// Part du soleil absorbée, sans compter la couleur.
    fn absorption(self) -> f32 {
        match self {
            Famille::Laine | Famille::Bois => 0.6,
            Famille::MousseFoin => 0.75,
            Famille::Neige => 0.2,
            Famille::Sable => 0.5,
            Famille::Terre => 0.8,
            Famille::Brique => 0.7,
            Famille::Pierre => 0.65,
            Famille::Verre => 0.0, // le verre laisse passer le soleil (transparence) : rien à absorber
            Famille::Metal => 0.5,
            Famille::Eau | Famille::Lave => 0.9,
            Famille::Glace => 0.3,
        }
    }
}

/// Ce que la simulation sait d'un bloc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloc {
    /// `None` : l'air passe (air, plante, torche, porte ouverte).
    pub famille: Option<Famille>,
    /// Part du soleil absorbée par un bloc opaque.
    pub absorption: f32,
    /// Part du soleil qui traverse : air 1, feuilles 0,4, verre 0,8, bloc opaque 0.
    pub transparence: f32,
    /// Puissance en watts (négative : la source refroidit).
    pub puissance: f32,
    /// Température imposée (lave).
    pub fixe: Option<f32>,
    /// Température que le bloc ne dépasse pas (glace qui fond) ; plus froid, il suit le calcul.
    pub plafond: Option<f32>,
    /// Température sous laquelle le bloc ne descend pas (eau qui gèle) ; plus chaud, il suit le calcul.
    pub plancher: Option<f32>,
    /// Rayonnement ressenti par le joueur proche : effet en °C au contact et portée en blocs. Il
    /// s'ajoute à la chaleur que la source verse dans l'air (`puissance`) : un feu de camp chauffe la
    /// pièce, et chauffe en plus la face du joueur qui le regarde. La glace n'y rayonne de froid
    /// que si l'air dépasse 1 °C : `sources_vues` en décide, qui connaît l'air.
    pub rayonnement: Option<(f32, f32)>,
    /// Froid en réserve, en joules (glace) : la chaleur que le bloc absorbe sans se réchauffer au-dessus
    /// de son plafond s'en retire ; vide, il fond (§8.5).
    pub reserve: Option<f32>,
    /// Ce que le bloc fait à l'air de la pièce qu'il touche (§8.4) : feux, foyers, plantes, grilles.
    pub souffle: Souffle,
}

impl Bloc {
    pub const AIR: Bloc = Bloc {
        famille: None,
        absorption: 0.0,
        transparence: 1.0,
        puissance: 0.0,
        fixe: None,
        plafond: None,
        plancher: None,
        rayonnement: None,
        reserve: None,
        souffle: Souffle::Rien,
    };

    fn plein(famille: Famille) -> Bloc {
        let transparence = if famille == Famille::Verre { 0.8 } else { 0.0 };
        Bloc {
            famille: Some(famille),
            absorption: famille.absorption(),
            transparence,
            puissance: 0.0,
            fixe: None,
            plafond: None,
            plancher: None,
            rayonnement: None,
            reserve: None,
            souffle: Souffle::Rien,
        }
    }

    pub fn est_air(&self) -> bool {
        self.famille.is_none()
    }

    /// La température `t` ramenée à ce que le bloc permet : imposée pour la lave, plafonnée pour la glace.
    fn borne(&self, t: f32) -> f32 {
        match (self.fixe, self.plafond, self.plancher) {
            (Some(f), _, _) => f,
            (None, Some(p), _) => t.min(p),
            (None, None, Some(p)) => t.max(p),
            (None, None, None) => t,
        }
    }
}

/// Absorption selon la couleur écrite dans le nom (`white_wool`, `black_concrete`…).
fn absorption_couleur(nom: &str) -> Option<f32> {
    const COULEURS: [(&str, f32); 16] = [
        ("light_gray", 0.45),
        ("light_blue", 0.45),
        ("white", 0.25),
        ("gray", 0.7),
        ("black", 0.92),
        ("brown", 0.8),
        ("red", 0.75),
        ("orange", 0.6),
        ("yellow", 0.45),
        ("lime", 0.55),
        ("green", 0.7),
        ("cyan", 0.6),
        ("blue", 0.75),
        ("purple", 0.75),
        ("magenta", 0.6),
        ("pink", 0.45),
    ];
    if let Some((_, a)) = COULEURS.iter().find(|(c, _)| nom.starts_with(c)) {
        return Some(*a);
    }
    if nom.contains("quartz") || nom.contains("calcite") || nom.contains("snow") {
        return Some(0.3);
    }
    if nom.contains("basalt")
        || nom.contains("blackstone")
        || nom.contains("deepslate")
        || nom.contains("obsidian")
        || nom == "coal_block"
    {
        return Some(0.9);
    }
    if nom.contains("sandstone") {
        return Some(0.45);
    }
    None
}

const BOIS: [&str; 12] = [
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
    "crimson", "warped", "bamboo",
];

fn famille_du_nom(nom: &str) -> Famille {
    let fin = |s: &str| nom.ends_with(s);
    if fin("_wool") || fin("_carpet") && nom != "moss_carpet" || fin("_bed") {
        Famille::Laine
    } else if matches!(
        nom,
        "moss_block" | "moss_carpet" | "hay_block" | "pale_moss_block"
    ) {
        Famille::MousseFoin
    } else if matches!(nom, "snow_block" | "snow" | "powder_snow") {
        Famille::Neige
    } else if nom.contains("glass") {
        Famille::Verre
    } else if nom.contains("copper") && !fin("_ore")
        || matches!(
            nom,
            "iron_block" | "gold_block" | "netherite_block" | "iron_door" | "iron_trapdoor"
        )
        || nom.contains("anvil")
    {
        Famille::Metal
    } else if fin("_planks")
        || fin("_log")
        || fin("_wood")
        || fin("_stem")
        || fin("_hyphae")
        || BOIS.iter().any(|b| nom.starts_with(b)) && !nom.contains("leaves")
        || matches!(
            nom,
            "chest"
                | "trapped_chest"
                | "barrel"
                | "crafting_table"
                | "bookshelf"
                | "campfire"
                | "soul_campfire"
        )
    {
        Famille::Bois
    } else if fin("_nylium")
        || matches!(
            nom,
            "dirt"
                | "grass_block"
                | "coarse_dirt"
                | "podzol"
                | "mycelium"
                | "rooted_dirt"
                | "mud"
                | "clay"
                | "farmland"
                | "dirt_path"
        )
    {
        Famille::Terre
    } else if matches!(
        nom,
        "sand"
            | "red_sand"
            | "gravel"
            | "suspicious_sand"
            | "suspicious_gravel"
            | "soul_sand"
            | "soul_soil"
    ) || fin("_concrete_powder")
    {
        Famille::Sable
    } else if nom.contains("brick")
        || nom.contains("terracotta")
        || fin("_concrete")
        || nom == "packed_mud"
    {
        Famille::Brique
    } else {
        Famille::Pierre
    }
}

/// Le bloc vu par la simulation, d'après son nom court (`oak_planks`), le fait que l'air le traverse,
/// qu'il soit allumé, et son nombre de bougies.
/// Froid en réserve d'un bloc de glace, en joules (valeur de jeu) ; la glace compactée en a quatre
/// fois plus, la glace bleue seize fois. Un bloc de glace posé dans une pièce à 15 °C, une face à
/// l'air, dure environ trois jours de jeu. Depuis que la face d'une glace qui fond est à son
/// plafond (`demi_resistance`, revue « frigo »), la glace échange plus vite : la réserve a été
/// relevée d'autant (50 MJ avant) pour garder ces durées.
pub const RESERVE_GLACE: f32 = 115e6;
/// Réserve d'un bloc de glace avant la revue « frigo » (17/12/2026), en joules. Elle sert à relire
/// les glaces entamées des sauvegardes d'avant (`jeu::etat`) et fixe le froid du gel.
pub const RESERVE_GLACE_AVANT_FRIGO: f32 = 50e6;
/// Froid qu'une source d'eau doit perdre pour geler, en joules : une mare gèle par sa surface, plus
/// vite qu'un bloc de glace entier ne fond (elle ne perd sa chaleur que par le dessus). Vers -10 °C,
/// une mare gèle en deux jours de jeu. Il vaut le huitième de la réserve d'un bloc de glace d'avant
/// la revue « frigo » : relever la réserve de la glace pour son échange plus vif ne devait pas
/// ralentir le gel des mares, qui n'a pas changé.
pub const RESERVE_GEL: f32 = RESERVE_GLACE_AVANT_FRIGO / 8.0;
/// L'eau douce gèle à 0 °C.
pub const GEL_EAU_DOUCE: f32 = 0.0;
/// L'eau de mer gèle dix degrés plus bas (décision de Kolann du 14/12/2026 : « l'eau salée gèle avec
/// 10° de différence donc à -10° au lieu de 0° »).
pub const GEL_EAU_DE_MER: f32 = -10.0;

pub fn bloc_du_nom(nom: &str, passable: bool, allume: bool, bougies: u8) -> Bloc {
    match nom {
        // L'eau de source gèle : elle ne descend pas sous 0 °C tant qu'elle n'a pas perdu le froid
        // d'un bloc de glace (§8.5). Le jeu dit si c'est une source ; l'eau qui coule ne gèle pas.
        "water" => {
            return Bloc {
                plancher: Some(GEL_EAU_DOUCE),
                reserve: Some(RESERVE_GEL),
                ..Bloc::plein(Famille::Eau)
            };
        }
        // L'eau de mer (fluide du mod) fait de même, dix degrés plus bas, avec le même froid à
        // perdre : la mer gèle à -20 °C comme une mare à -10 °C.
        "sea_water" => {
            return Bloc {
                plancher: Some(GEL_EAU_DE_MER),
                reserve: Some(RESERVE_GEL),
                ..Bloc::plein(Famille::Eau)
            };
        }
        "bubble_column" | "seagrass" | "tall_seagrass" | "kelp" | "kelp_plant" => {
            return Bloc::plein(Famille::Eau);
        }
        "lava" => {
            return Bloc {
                fixe: Some(90.0),
                rayonnement: Some((50.0, 6.0)),
                ..Bloc::plein(Famille::Lave)
            };
        }
        "frosted_ice" => {
            // La glace givrée (marche sur l'eau) fond déjà d'elle-même dans le jeu.
            return Bloc {
                plafond: Some(0.0),
                rayonnement: Some((-4.0, 4.0)),
                ..Bloc::plein(Famille::Glace)
            };
        }
        "ice" => {
            return Bloc {
                plafond: Some(0.0),
                rayonnement: Some((-4.0, 4.0)),
                reserve: Some(RESERVE_GLACE),
                ..Bloc::plein(Famille::Glace)
            };
        }
        "packed_ice" => {
            return Bloc {
                plafond: Some(-3.0),
                rayonnement: Some((-6.0, 4.0)),
                reserve: Some(RESERVE_GLACE * 4.0),
                ..Bloc::plein(Famille::Glace)
            };
        }
        "blue_ice" => {
            return Bloc {
                plafond: Some(-8.0),
                rayonnement: Some((-8.0, 4.0)),
                reserve: Some(RESERVE_GLACE * 16.0),
                ..Bloc::plein(Famille::Glace)
            };
        }
        _ => {}
    }
    let Source { puissance, rayonnement, souffle } = source_du_nom(nom, allume, bougies);
    // Une trappe ouverte et des barreaux aèrent comme une grille (revue F8) : la pièce reste close,
    // l'air et un peu de chaleur passent.
    let grille = souffle == Souffle::Grille || (passable && nom.ends_with("_trapdoor"));
    // Petits objets que l'air contourne : ils ne ferment pas une pièce et n'isolent rien.
    let petit = nom == "candle"
        || nom.ends_with("_candle")
        || matches!(nom, "chain" | "iron_chain" | "flower_pot" | "lantern" | "soul_lantern")
        || nom.starts_with("potted_")
        || nom.ends_with("_fence")
        || nom.ends_with("_roots")
        || nom.ends_with("_fungus");
    if (passable || petit) && !grille {
        let transparence = if nom.ends_with("_leaves") { 0.4 } else { 1.0 };
        return Bloc {
            transparence,
            puissance,
            rayonnement,
            souffle,
            ..Bloc::AIR
        };
    }
    let famille = famille_du_nom(nom);
    let mut b = Bloc::plein(famille);
    if grille {
        // La grille d'aération (grille de cuivre du jeu) laisse fuir la chaleur comme une vitre, et
        // passer un peu de jour par ses trous (§8.4).
        b = Bloc::plein(Famille::Verre);
        b.transparence = 0.5;
    }
    b.souffle = if grille { Souffle::Grille } else { souffle };
    if let Some(a) = absorption_couleur(nom) {
        b.absorption = a;
    }
    if nom == "tinted_glass" {
        // Le verre teinté arrête la lumière : il prend le soleil comme un bloc sombre.
        b.transparence = 0.0;
        b.absorption = 0.9;
    }
    b.puissance = puissance;
    b.rayonnement = rayonnement;
    b
}

/// Ce qu'un bloc donne à la pièce : chaleur (W), rayonnement ressenti (°C, portée) et souffle (ce
/// qu'il fait à l'air). La seule table des feux, lampes, foyers, plantes et grilles (revue F12) :
/// la chaleur de la simulation, le ressenti des sources et l'air la lisent tous.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub puissance: f32,
    pub rayonnement: Option<(f32, f32)>,
    pub souffle: Souffle,
}

/// Le nom à chercher dans la table pour un identifiant de bloc : le nom court pour le jeu et les
/// autres mods, l'identifiant entier pour les blocs du mod (revue F13 : le `stove` d'un autre mod
/// ne chauffe pas comme le poêle).
pub fn nom_de_table(id: &str) -> &str {
    if id.starts_with("realistic_survival:") {
        id
    } else {
        id.rsplit(':').next().unwrap_or(id)
    }
}

/// La table des sources, par nom (`nom_de_table`) ; `allume` : propriété `lit` ; `bougies` : nombre
/// de bougies d'un bloc de bougies.
pub fn source_du_nom(nom: &str, allume: bool, bougies: u8) -> Source {
    let n = bougies.max(1) as f32;
    let bougie = nom == "candle" || nom.ends_with("_candle");
    let (puissance, rayonnement, souffle) = match nom {
        "campfire" if allume => (1500.0, Some((10.0, 6.0)), Souffle::Feu { conso: qualite::CONSO_FEU_DE_CAMP, etouffe: true }),
        "soul_campfire" if allume => (-800.0, Some((-6.0, 5.0)), Souffle::Rien),
        // Le feu posé sur un bloc ne s'étouffe pas : il brûle ce qui le porte.
        "fire" => (2500.0, Some((8.0, 4.0)), Souffle::Feu { conso: qualite::CONSO_FEU_DE_CAMP, etouffe: false }),
        "soul_fire" => (-400.0, Some((-3.0, 3.0)), Souffle::Rien),
        "torch" | "wall_torch" | "copper_torch" | "copper_wall_torch" => {
            (60.0, Some((1.0, 2.0)), Souffle::Feu { conso: -0.2, etouffe: true })
        }
        "soul_torch" | "soul_wall_torch" => (40.0, None, Souffle::Rien),
        "lantern" => (80.0, Some((1.5, 3.0)), Souffle::Rien),
        "soul_lantern" => (60.0, None, Souffle::Rien),
        "furnace" | "smoker" if allume => (800.0, Some((5.0, 4.0)), Souffle::Feu { conso: -2.0, etouffe: true }),
        "blast_furnace" if allume => (1200.0, Some((5.0, 4.0)), Souffle::Feu { conso: -2.0, etouffe: true }),
        "magma_block" => (300.0, Some((3.0, 2.0)), Souffle::Rien),
        // Cheminée et poêle du mod (lot C, §8.2) : « +12 °C » et « +10 °C pour toute la pièce ».
        // Leur chaleur va à la pièce seule, pas au conduit (`reclasser`).
        crate::domaine::chauffage::CHEMINEE if allume => {
            (PUISSANCE_CHEMINEE, Some((12.0, 8.0)), Souffle::Foyer { sans_conduit: qualite::CONSO_FEU_DE_CAMP })
        }
        crate::domaine::chauffage::POELE if allume => (PUISSANCE_POELE, Some((10.0, 8.0)), Souffle::Foyer { sans_conduit: 0.0 }),
        // Chaque bougie chauffe un peu et brûle un peu d'air.
        _ if bougie && allume => (40.0 * n, Some((RAYONNEMENT_BOUGIE * n, 1.5)), Souffle::Feu { conso: -0.2 * n, etouffe: true }),
        "moss_block" | "moss_carpet" | "azalea_leaves" | "azalea" | "cave_vines" | "cave_vines_plant" => {
            (0.0, None, Souffle::Plante { production: 0.5 })
        }
        "flowering_azalea_leaves" | "flowering_azalea" | "spore_blossom" => (0.0, None, Souffle::Plante { production: 1.0 }),
        _ if qualite::est_grille(nom) => (0.0, None, Souffle::Grille),
        _ => (0.0, None, Souffle::Rien),
    };
    Source { puissance, rayonnement, souffle }
}

/// Puissance d'une cheminée allumée, en W : un peu plus qu'un feu (`+12 °C pour toute la pièce`).
pub const PUISSANCE_CHEMINEE: f32 = 2000.0;
/// Puissance d'un poêle allumé, en W (`+10 °C pour toute la pièce`).
pub const PUISSANCE_POELE: f32 = 1600.0;

/// Effet ressenti d'une bougie allumée, au contact (°C) : quatre bougies réchauffent les mains, pas la pièce.
const RAYONNEMENT_BOUGIE: f32 = 0.3;

/// Port de lecture du monde. `None` : bloc inconnu (chunk non chargé), compté comme l'air du dehors.
pub trait LecteurThermique {
    fn bloc(&self, pos: [i32; 3]) -> Option<Bloc>;
}

/// Ce qui entoure la zone au moment du calcul.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conditions {
    /// Air du dehors (ou de la grotte, sous terre).
    pub t_dehors: f32,
    /// Sol profond, sous le fond de la zone : moyenne de l'année du lieu.
    pub t_sol: f32,
    pub vent_kmh: f32,
    /// Soleil sur une surface horizontale, en W/m² (0 la nuit et sous terre).
    pub soleil: f32,
    /// Écart entre le ciel et l'air, vu par une face à découvert : 4 °C par ciel clair, 1 couvert.
    pub ecart_ciel: f32,
}

impl Conditions {
    /// Conditions sans soleil ni vent, utiles aux tests.
    pub fn calmes(t_dehors: f32, t_sol: f32) -> Conditions {
        Conditions {
            t_dehors,
            t_sol,
            vent_kmh: 0.0,
            soleil: 0.0,
            ecart_ciel: 0.0,
        }
    }

    fn resistance_dehors(&self) -> f32 {
        1.0 / (8.0 + 0.6 * self.vent_kmh.clamp(0.0, 150.0))
    }
}

/// Soleil au zénith sur une surface horizontale, par ciel clair (W/m², valeur de jeu). Il se
/// multiplie par la force du soleil (`climat::force_soleil`, sinus de sa hauteur réelle) : environ
/// 400 W/m² à midi au cœur de l'été (67°), 150 au cœur de l'hiver (21°). Sous les tropiques, le
/// soleil reste haut toute l'année.
pub const SOLEIL_ZENITH: f32 = 430.0;

/// Conditions du lieu, maintenant et en moyenne sur la journée (pour la mise à l'équilibre).
/// `env` est l'environnement de la tête du joueur ; le dehors est le même lieu vu à découvert.
pub fn conditions_du_lieu(
    env: &Environnement,
    date: &Date,
    meteo: &MeteoJour,
    r: &Reglages,
    vent_kmh: f32,
) -> (Conditions, Conditions) {
    let mut dehors = env.clone();
    dehors.ciel_visible = !env.sous_terre;
    let sans_soleil = env.sous_terre || matches!(env.famille, Climat::Nether | Climat::End);
    // Couvert et pluie de l'heure (`climat::temps_du_lieu`, la seule règle) : le soleil passe à 30 %
    // sous les nuages et à 15 % sous la pluie ; le ciel froid d'une face à découvert vaut 4 °C par
    // ciel clair, 1 couvert. Sous les tropiques, chaque heure a sa pluie (revue F4, F7).
    let soleil = |a_l_heure: &Environnement| {
        if sans_soleil {
            return 0.0;
        }
        let t = climat::temps_du_lieu(a_l_heure, date, meteo, r);
        let nuages = 1.0 - 0.7 * t.couvert - 0.15 * t.pluie;
        SOLEIL_ZENITH * climat::force_soleil_a(env, a_l_heure.heure) * nuages.clamp(0.15, 1.0)
    };
    let ecart_ciel = if sans_soleil {
        0.0
    } else {
        4.0 - 3.0 * climat::temps_du_lieu(&dehors, date, meteo, r).couvert.clamp(0.0, 1.0)
    };
    let maintenant = Conditions {
        t_dehors: climat::ambiante(&dehors, date, meteo, r),
        t_sol: climat::temperature_sol(env, r),
        vent_kmh: if env.sous_terre {
            0.0
        } else {
            vent_kmh.max(0.0)
        },
        soleil: soleil(&dehors),
        ecart_ciel,
    };
    // Moyenne du jour pondérée par le temps réel (D3) : une nuit d'hiver de 15 h pèse ses 15 h.
    const HEURES: [f32; 6] = [2.0, 6.0, 10.0, 14.0, 18.0, 22.0];
    let (mut t_moyenne, mut soleil_moyen, mut poids) = (0.0, 0.0, 0.0);
    for h in HEURES {
        dehors.heure = h;
        let p = crate::domaine::jour::poids_reel(&env.ciel, h);
        t_moyenne += climat::ambiante(&dehors, date, meteo, r) * p;
        soleil_moyen += soleil(&dehors) * p;
        poids += p;
    }
    let poids = if poids > 0.0 { poids } else { 1.0 };
    let (t_moyenne, soleil_moyen) = (t_moyenne / poids, soleil_moyen / poids);
    let moyennes = Conditions {
        t_dehors: t_moyenne,
        soleil: soleil_moyen,
        ..maintenant
    };
    (maintenant, moyennes)
}

/// Un volume d'air connexe : une pièce close, ou le dehors.
#[derive(Clone, Debug)]
struct Piece {
    exterieure: bool,
    /// Le volume touche un côté ou le fond de la zone : on ne sait pas ce qu'il y a derrière. Pour
    /// la chaleur, il reste une pièce ; pour l'air, c'est l'air du lieu (revue F1 : une galerie de
    /// mine n'est pas une pièce close).
    coupee: bool,
    volume: u32,
    t: f32,
    puissance: f32,
    /// Soleil entré par les vitres et absorbé par le sol de la pièce (m² équivalents).
    soleil: f32,
    /// Qualité de l'air, de 0 à 100 % (§8.4) ; celle du lieu pour le dehors.
    air: f32,
    /// Ce qui pèse sur l'air de la pièce : feux et grilles (relus au reclassement), plantes
    /// éclairées et occupants (notés par le jeu toutes les 10 s).
    bilan: Bilan,
}

impl Piece {
    /// Une pièce close pour l'air : ni le dehors, ni coupée par la zone, et 1 000 blocs au plus.
    fn close(&self) -> bool {
        !self.exterieure && !self.coupee && self.volume <= qualite::VOLUME_PIECE_MAX
    }
}

/// L'air à une position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub t: f32,
    /// Une pièce close (à l'abri), et non le dehors.
    pub piece: bool,
    pub volume: u32,
    /// Puissance des sources versée dans ce volume (feux, lampes, bougies ; négative pour la glace d'âme), en W.
    pub puissance: f32,
    /// Le soleil entre par des vitres et chauffe ce volume.
    pub vitrage: bool,
    /// Qualité de l'air de ce volume, de 0 à 100 % (§8.4).
    pub qualite: f32,
    /// Une pièce close pour l'air (`Piece::close`) ; sinon, la qualité est l'air du lieu.
    pub close: bool,
}

/// Ce qui touche une face d'un bloc plein.
#[derive(Clone, Copy)]
struct Face {
    conductance: f32,
    t: f32,
    /// Pièce close de l'autre côté.
    piece: u32,
}

// Directions des six faces, dans cet ordre : x+, x-, y+, y-, z+, z- (voir `Zone::voisin`).
const HAUT: usize = 2;
const BAS: usize = 3;

/// Bornes physiques des températures internes de la zone, les mêmes que le jeu applique en sortie.
/// La sur-relaxation de la mise à l'équilibre, sans inertie, mènerait une cabane de laine chauffée
/// par un feu de camp au-delà de 200 °C : rien dans le monde ne justifie un mur plus chaud qu'un
/// four, et un mur à 200 °C fausserait ensuite des heures de calcul après l'extinction du feu.
pub const T_INTERNE_MIN: f32 = -60.0;
pub const T_INTERNE_MAX: f32 = 120.0;

/// Une température calculée ramenée à la plage physique ; une valeur non finie ne doit pas rester
/// dans la zone : elle repart de `repli` (l'air du dehors).
fn physique(t: f32, repli: f32) -> f32 {
    if t.is_finite() {
        t.clamp(T_INTERNE_MIN, T_INTERNE_MAX)
    } else {
        repli
    }
}

/// Itérations de mise à l'équilibre faites par `lire`.
pub const ITERATIONS_LECTURE: u32 = 150;
/// Plus grand écart d'une itération de mise à l'équilibre (°C) sous lequel la zone est dite à
/// l'équilibre : bien en dessous de ce que le joueur ressent.
const CONVERGENCE: f32 = 0.01;
/// Pas le plus long d'`avancer_longtemps`, en secondes de jeu, et nombre de pas au plus : chaque pas
/// reste une moyenne à poids positifs, donc stable ; une minute de jeu par pas suit encore bien la
/// lente dérive des murs, et trente pas tiennent dans un tick.
const PAS_LONG: f32 = 60.0;
const PAS_LONGS_MAX: u32 = 30;

/// Conductance d'un trou à fumée d'un bloc (W/K) : l'air chaud monte et s'en va, bien plus vite
/// qu'à travers une vitre.
const G_TROU: f32 = 30.0;

/// Au plus tant de plantes regardées par zone (lumière lue au jeu).
const PLANTES_MAX: usize = 128;

/// Boîte de recherche des sources qui rayonnent, autour de la tête du joueur.
const BOITE_SOURCES: ([i32; 3], [i32; 3]) = ([-6, -3, -6], [6, 4, 6]);
/// Au plus autant de rayons, vers les sources les plus proches : près d'un lac de lave, seules les
/// sources proches comptent (G-C3).
const RAYONS_MAX: usize = 24;

/// Tampons gardés d'un appel à l'autre : le chemin chaud (`pas`, `equilibre`, `reclasser`,
/// `recentrer`) n'alloue rien une fois la zone lue.
#[derive(Default)]
struct Tampons {
    ancien: Vec<f32>,
    g_piece: Vec<f32>,
    gt_piece: Vec<f32>,
    file: VecDeque<usize>,
    liste: Vec<(usize, [usize; 3])>,
    neuf: Vec<bool>,
    // L'état d'avant un recentrage, le temps de recopier ce qui reste dans la zone.
    blocs: Vec<Bloc>,
    t: Vec<f32>,
    qa: Vec<f32>,
    piece_de: Vec<u32>,
    pieces: Vec<Piece>,
    sol_dessous: Vec<bool>,
}

/// Une zone de blocs et leurs températures.
pub struct Zone {
    origine: [i32; 3],
    dims: [usize; 3],
    blocs: Vec<Bloc>,
    t: Vec<f32>,
    /// Qualité de l'air de chaque case d'air, gardée d'un reclassement à l'autre comme la température.
    qa: Vec<f32>,
    /// Air du lieu, à découvert : celui du dehors et des cases nouvelles.
    air_dehors: f32,
    piece_de: Vec<u32>,
    pieces: Vec<Piece>,
    /// Trous à fumée : (pièce du dessous, volume du dessus) pour chaque trou d'un bloc dans un
    /// plafond (revue F8). Le trou laisse fuir un peu de chaleur et aère comme une grille.
    trous: Vec<(u32, u32)>,
    /// Part du soleil absorbée par chaque bloc.
    soleil: Vec<f32>,
    /// La face du dessus voit le ciel.
    ciel: Vec<bool>,
    /// Puissance gardée par un bloc plein qui ne touche aucun air.
    puissance_propre: Vec<f32>,
    /// Par colonne (`x + largeur * z`) : le bloc juste sous la zone est plein. La face basse de la
    /// couche du fond touche alors le sol profond ; sinon (tour, pilotis, île volante) l'air du dehors.
    sol_dessous: Vec<bool>,
    /// Plus grand écart de la dernière itération de mise à l'équilibre ; infini tant qu'aucune n'a
    /// tourné depuis le dernier reclassement.
    ecart_equilibre: f32,
    /// Chaleur absorbée par les blocs de glace pendant les pas depuis le dernier `prendre_fonte`,
    /// par position : ce qui leur a été retiré de froid.
    fonte: HashMap<[i32; 3], f32>,
    /// Froid perdu par les blocs d'eau sous 0 °C, de même, en joules.
    gel: HashMap<[i32; 3], f32>,
    /// Plantes éclairées et têtes des occupants, notées par le jeu toutes les 10 s : reprises à
    /// chaque reclassement, qui refait les pièces.
    plantes_notees: Vec<([i32; 3], f32)>,
    occupants_notes: Vec<[i32; 3]>,
    tampons: Tampons,
}

impl Zone {
    /// Lit la zone dont `origine` est le coin bas, puis la met à l'équilibre avec `moyennes`.
    pub fn lire(
        origine: [i32; 3],
        dims: [usize; 3],
        lecteur: &dyn LecteurThermique,
        moyennes: &Conditions,
    ) -> Zone {
        Zone::lire_partiel(origine, dims, lecteur, moyennes, ITERATIONS_LECTURE)
    }

    /// Comme `lire`, mais avec `iterations` itérations de mise à l'équilibre seulement : le jeu en
    /// fait peu à l'arrivée du joueur et finit par `equilibre_partiel` au fil des secondes, sans pic
    /// de calcul dans un seul tick. Le résultat final est le même qu'avec `lire`.
    pub fn lire_partiel(
        origine: [i32; 3],
        dims: [usize; 3],
        lecteur: &dyn LecteurThermique,
        moyennes: &Conditions,
        iterations: u32,
    ) -> Zone {
        let n = dims[0] * dims[1] * dims[2];
        let mut z = Zone {
            origine,
            dims,
            blocs: vec![Bloc::AIR; n],
            t: vec![moyennes.t_dehors; n],
            qa: vec![100.0; n],
            air_dehors: 100.0,
            piece_de: vec![AUCUNE; n],
            pieces: Vec::new(),
            trous: Vec::new(),
            soleil: vec![0.0; n],
            ciel: vec![false; n],
            puissance_propre: vec![0.0; n],
            sol_dessous: vec![false; dims[0] * dims[2]],
            ecart_equilibre: f32::INFINITY,
            fonte: HashMap::new(),
            gel: HashMap::new(),
            plantes_notees: Vec::new(),
            occupants_notes: Vec::new(),
            tampons: Tampons::default(),
        };
        for i in 0..n {
            z.blocs[i] = lecteur.bloc(z.position(i)).unwrap_or(Bloc::AIR);
            z.t[i] = z.blocs[i].borne(z.t[i]);
        }
        for zz in 0..dims[2] {
            for x in 0..dims[0] {
                z.sol_dessous[x + dims[0] * zz] = z.lire_sol(x, zz, lecteur);
            }
        }
        z.reclasser();
        z.equilibre(moyennes, iterations);
        z
    }

    pub fn origine(&self) -> [i32; 3] {
        self.origine
    }

    pub fn dims(&self) -> [usize; 3] {
        self.dims
    }

    fn indice(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.dims[0] * (y + self.dims[1] * z)
    }

    /// Coordonnées d'un indice : réservé aux chemins froids, la boucle chaude les connaît déjà.
    fn coordonnees(&self, i: usize) -> [usize; 3] {
        let x = i % self.dims[0];
        let y = (i / self.dims[0]) % self.dims[1];
        let z = i / (self.dims[0] * self.dims[1]);
        [x, y, z]
    }

    fn position(&self, i: usize) -> [i32; 3] {
        let c = self.coordonnees(i);
        [0, 1, 2].map(|a| self.origine[a].saturating_add(c[a] as i32))
    }

    fn indice_de(&self, pos: [i32; 3]) -> Option<usize> {
        let mut c = [0usize; 3];
        for a in 0..3 {
            // Arithmétique contrôlée : une position au bord du monde ne déborde pas (G-C10).
            let d = pos[a].checked_sub(self.origine[a])?;
            if d < 0 || d as usize >= self.dims[a] {
                return None;
            }
            c[a] = d as usize;
        }
        Some(self.indice(c[0], c[1], c[2]))
    }

    /// Voisin de la case `i`, de coordonnées `c`, dans la direction `d` : un simple décalage
    /// d'indice, sans division (O2 : la mise à l'équilibre en fait des millions).
    #[inline]
    fn voisin(&self, i: usize, c: [usize; 3], d: usize) -> Option<usize> {
        let [nx, ny, nz] = self.dims;
        match d {
            0 => (c[0] + 1 < nx).then_some(i + 1),
            1 => (c[0] > 0).then(|| i - 1),
            2 => (c[1] + 1 < ny).then_some(i + nx),
            3 => (c[1] > 0).then(|| i - nx),
            4 => (c[2] + 1 < nz).then_some(i + nx * ny),
            _ => (c[2] > 0).then(|| i - nx * ny),
        }
    }

    /// Un trou à fumée : une case d'air d'un bloc de large percée dans un plafond (ses quatre voisines
    /// de côté sont pleines), avec de l'air au-dessus et une pièce en dessous. La pièce du dessous
    /// reste une pièce : elle chauffe moins et s'aère comme par une grille (revue F8).
    fn est_trou(&self, i: usize) -> bool {
        let c = self.coordonnees(i);
        let [nx, ny, nz] = self.dims;
        if !self.blocs[i].est_air() || c[0] == 0 || c[2] == 0 || c[0] + 1 >= nx || c[2] + 1 >= nz || c[1] == 0 || c[1] + 1 >= ny {
            return false;
        }
        let air = |j: usize| self.blocs[j].est_air();
        let (dessus, dessous) = (i + nx, i - nx);
        if !air(dessus) || !air(dessous) {
            return false;
        }
        let cotes = [0, 1, 4, 5];
        if cotes.iter().any(|&d| self.voisin(i, c, d).is_some_and(air)) {
            return false;
        }
        let cb = self.coordonnees(dessous);
        cotes.iter().any(|&d| self.voisin(dessous, cb, d).is_some_and(air))
    }

    /// Ce que les trous à fumée ajoutent aux échanges des pièces : chaque trou relie la pièce du
    /// dessous au volume du dessus (le dehors, ou une autre pièce).
    fn fuites_des_trous(&self, t_dehors: f32, g: &mut [f32], gt: &mut [f32]) {
        let t_de = |k: u32| {
            let p = &self.pieces[k as usize];
            if p.exterieure { t_dehors } else { p.t }
        };
        for &(bas, haut) in &self.trous {
            for (a, b) in [(bas, haut), (haut, bas)] {
                if !self.pieces[a as usize].exterieure {
                    g[a as usize] += G_TROU;
                    gt[a as usize] += G_TROU * t_de(b);
                }
            }
        }
    }

    /// Le bloc juste sous la colonne (`x`, `z`) est plein. Un bloc inconnu compte comme de l'air,
    /// comme partout ailleurs dans la zone.
    fn lire_sol(&self, x: usize, z: usize, lecteur: &dyn LecteurThermique) -> bool {
        let pos = [
            self.origine[0].saturating_add(x as i32),
            self.origine[1].saturating_sub(1),
            self.origine[2].saturating_add(z as i32),
        ];
        lecteur.bloc(pos).is_some_and(|b| !b.est_air())
    }

    /// L'air à une position, ou `None` si la case est pleine ou hors de la zone.
    pub fn air_a(&self, pos: [i32; 3]) -> Option<Air> {
        let i = self.indice_de(pos)?;
        let p = self.pieces.get(*self.piece_de.get(i)? as usize)?;
        Some(Air {
            t: p.t,
            piece: !p.exterieure,
            volume: p.volume,
            puissance: p.puissance,
            vitrage: p.soleil > 0.0,
            qualite: p.air,
            close: p.close(),
        })
    }

    /// Température d'un bloc (plein ou d'air).
    pub fn temperature(&self, pos: [i32; 3]) -> Option<f32> {
        let i = self.indice_de(pos)?;
        match self.pieces.get(self.piece_de[i] as usize) {
            Some(p) => Some(p.t),
            None => Some(self.t[i]),
        }
    }

    /// L'air que touche un rangement (coffre, tonneau) en `pos` : un coffre est un bloc plein, il n'a
    /// pas d'air à lui ; ce qu'il garde prend la température de la pièce close contre ses faces
    /// (revue « frigo » : un coffre dans une pièce froide en avait la température du lieu). Les faces
    /// vers le dehors ne comptent pas ; contre plusieurs pièces closes, la plus froide. `None` s'il
    /// ne touche aucune pièce close ; une case d'air rend sa pièce, comme `air_a`.
    pub fn air_contre(&self, pos: [i32; 3]) -> Option<f32> {
        let i = self.indice_de(pos)?;
        if self.blocs[i].est_air() {
            return self.air_a(pos).filter(|a| a.piece).map(|a| a.t);
        }
        let c = self.coordonnees(i);
        (0..6)
            .filter_map(|d| self.voisin(i, c, d))
            .filter(|&j| self.blocs[j].est_air())
            .filter_map(|j| self.pieces.get(self.piece_de[j] as usize))
            .filter(|p| !p.exterieure)
            .map(|p| p.t)
            .reduce(f32::min)
    }

    /// Nombre de pièces closes de la zone.
    pub fn nombre_de_pieces(&self) -> usize {
        self.pieces.iter().filter(|p| !p.exterieure).count()
    }

    /// La dernière mise à l'équilibre a convergé : plus rien ne bouge d'une itération à l'autre.
    /// Faux après un reclassement (bloc posé ou cassé, recentrage) tant qu'aucune itération n'a tourné.
    pub fn a_converge(&self) -> bool {
        self.ecart_equilibre < CONVERGENCE
    }

    /// Relit une tranche verticale (`x` de 0 à la largeur). Renvoie vrai si un bloc a changé.
    pub fn relire_tranche(&mut self, x: usize, lecteur: &dyn LecteurThermique) -> bool {
        if x >= self.dims[0] {
            return false;
        }
        let mut change = false;
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                let i = self.indice(x, y, z);
                let b = lecteur.bloc(self.position(i)).unwrap_or(Bloc::AIR);
                if b != self.blocs[i] {
                    // Un bloc posé prend la température de l'air qu'il remplace, un bloc cassé laisse
                    // la sienne à l'air : rien ne saute.
                    self.blocs[i] = b;
                    self.t[i] = b.borne(self.t[i]);
                    change = true;
                }
            }
            // Le bloc sous la zone se pose et se casse aussi : un pilier qu'on retire décolle la tour du sol.
            let k = x + self.dims[0] * z;
            let sol = self.lire_sol(x, z, lecteur);
            if sol != self.sol_dessous[k] {
                self.sol_dessous[k] = sol;
                change = true;
            }
        }
        if change {
            self.reclasser();
        }
        change
    }

    /// Déplace la zone pour que `origine` soit son nouveau coin : garde ce qui reste dedans, lit le
    /// reste et ne met à l'équilibre que les blocs nouveaux.
    pub fn recentrer(
        &mut self,
        origine: [i32; 3],
        lecteur: &dyn LecteurThermique,
        moyennes: &Conditions,
    ) {
        let n = self.blocs.len();
        let dims = self.dims;
        let [nx, ny, nz] = dims;
        let ancienne = self.origine;
        // L'ancien état passe dans les tampons, le nouveau se construit dans les vecteurs de la zone :
        // les deux jeux de vecteurs servent tour à tour, rien n'est réalloué.
        let mut tp = std::mem::take(&mut self.tampons);
        std::mem::swap(&mut self.blocs, &mut tp.blocs);
        std::mem::swap(&mut self.t, &mut tp.t);
        std::mem::swap(&mut self.qa, &mut tp.qa);
        std::mem::swap(&mut self.piece_de, &mut tp.piece_de);
        std::mem::swap(&mut self.pieces, &mut tp.pieces);
        std::mem::swap(&mut self.sol_dessous, &mut tp.sol_dessous);
        self.origine = origine;
        self.blocs.clear();
        self.blocs.resize(n, Bloc::AIR);
        self.t.clear();
        self.t.resize(n, moyennes.t_dehors);
        self.qa.clear();
        self.qa.resize(n, self.air_dehors);
        tp.neuf.clear();
        tp.neuf.resize(n, false);
        // Coordonnée dans l'ancienne zone, le long d'un axe.
        let ancien = |pos: i32, a: usize| -> Option<usize> {
            let d = pos.checked_sub(ancienne[a])?;
            (d >= 0 && (d as usize) < dims[a]).then_some(d as usize)
        };
        let mut i = 0;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let pos = [x, y, z].map(|c| c as i32);
                    let pos = [0, 1, 2].map(|a| origine[a].saturating_add(pos[a]));
                    match (ancien(pos[0], 0), ancien(pos[1], 1), ancien(pos[2], 2)) {
                        (Some(ax), Some(ay), Some(az)) => {
                            let j = ax + nx * (ay + ny * az);
                            self.blocs[i] = tp.blocs[j];
                            self.t[i] = match tp.pieces.get(tp.piece_de[j] as usize) {
                                Some(p) => p.t,
                                None => tp.t[j],
                            };
                            self.qa[i] = match tp.pieces.get(tp.piece_de[j] as usize) {
                                Some(p) => p.air,
                                None => tp.qa[j],
                            };
                        }
                        _ => {
                            self.blocs[i] = lecteur.bloc(pos).unwrap_or(Bloc::AIR);
                            self.t[i] = self.blocs[i].borne(self.t[i]);
                            tp.neuf[i] = true;
                        }
                    }
                    i += 1;
                }
            }
        }
        self.sol_dessous.clear();
        self.sol_dessous.resize(nx * nz, false);
        for z in 0..nz {
            for x in 0..nx {
                let px = origine[0].saturating_add(x as i32);
                let pz = origine[2].saturating_add(z as i32);
                self.sol_dessous[x + nx * z] = match (ancien(px, 0), ancien(pz, 2)) {
                    // Même fond et colonne déjà connue : rien à relire.
                    (Some(ax), Some(az)) if origine[1] == ancienne[1] => {
                        tp.sol_dessous[ax + nx * az]
                    }
                    _ => self.lire_sol(x, z, lecteur),
                };
            }
        }
        let neuf = std::mem::take(&mut tp.neuf);
        self.tampons = tp;
        self.reclasser();
        self.equilibre_local(moyennes, 40, &neuf);
        self.tampons.neuf = neuf;
    }

    /// Met à l'équilibre les seuls blocs marqués, sans toucher aux pièces ni aux autres blocs : le
    /// recentrage d'un joueur qui marche ne relance pas le calcul de toute la zone.
    fn equilibre_local(&mut self, c: &Conditions, iterations: u32, marques: &[bool]) {
        let mut liste = std::mem::take(&mut self.tampons.liste);
        liste.clear();
        let [nx, ny, nz] = self.dims;
        let mut i = 0;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let b = &self.blocs[i];
                    if marques[i] && !b.est_air() && b.fixe.is_none() {
                        liste.push((i, [x, y, z]));
                    }
                    i += 1;
                }
            }
        }
        for _ in 0..iterations {
            for &(i, xyz) in &liste {
                let (mut g, mut gt) = (0.0f32, 0.0f32);
                for f in self.faces(i, xyz, c, &self.t).iter().flatten() {
                    g += f.conductance;
                    gt += f.conductance * f.t;
                }
                if g > 0.0 {
                    let cible = (gt + self.puissance_propre[i]) / g;
                    let t = self.t[i] + OMEGA * (cible - self.t[i]);
                    self.t[i] = self.blocs[i].borne(physique(t, c.t_dehors));
                }
            }
        }
        self.tampons.liste = liste;
    }

    /// Regroupe l'air en volumes, répartit les sources et suit le soleil colonne par colonne.
    fn reclasser(&mut self) {
        let n = self.blocs.len();
        let ny = self.dims[1];
        // Les blocs ont changé : l'équilibre d'avant ne vaut plus.
        self.ecart_equilibre = f32::INFINITY;
        self.piece_de.clear();
        self.piece_de.resize(n, AUCUNE);
        self.pieces.clear();
        let mut file = std::mem::take(&mut self.tampons.file);
        file.clear();
        let trous: Vec<usize> = (0..n).filter(|&i| self.est_trou(i)).collect();
        // Le remplissage ne passe pas d'un trou à fumée à la pièce du dessous : la pièce reste close.
        let coupe = |i: usize, j: usize, nx: usize| (j + nx == i || i + nx == j) && (trous.contains(&i.max(j)));
        for depart in 0..n {
            if !self.blocs[depart].est_air() || self.piece_de[depart] != AUCUNE {
                continue;
            }
            let id = self.pieces.len() as u32;
            let mut piece = Piece {
                exterieure: false,
                coupee: false,
                volume: 0,
                t: 0.0,
                puissance: 0.0,
                soleil: 0.0,
                air: 0.0,
                bilan: Bilan::default(),
            };
            let mut somme = 0.0f64;
            let mut somme_air = 0.0f64;
            self.piece_de[depart] = id;
            file.push_back(depart);
            while let Some(i) = file.pop_front() {
                piece.volume += 1;
                somme += self.t[i] as f64;
                somme_air += self.qa[i] as f64;
                let c = self.coordonnees(i);
                // Un volume est le dehors s'il monte jusqu'au haut de la zone. Une salle ou une galerie
                // coupée par un côté ou par le fond reste une pièce : sa partie hors de la zone n'échange rien.
                if c[1] + 1 == ny {
                    piece.exterieure = true;
                }
                if c[1] == 0 || c[0] == 0 || c[2] == 0 || c[0] + 1 == self.dims[0] || c[2] + 1 == self.dims[2] {
                    piece.coupee = true;
                }
                for d in 0..6 {
                    if let Some(j) = self.voisin(i, c, d)
                        && self.blocs[j].est_air()
                        && self.piece_de[j] == AUCUNE
                        && !((d == 2 || d == 3) && coupe(i, j, self.dims[0]))
                    {
                        self.piece_de[j] = id;
                        file.push_back(j);
                    }
                }
            }
            piece.t = (somme / piece.volume as f64) as f32;
            piece.air = if !piece.close() {
                self.air_dehors
            } else {
                ((somme_air / piece.volume as f64) as f32).clamp(0.0, 100.0)
            };
            self.pieces.push(piece);
        }
        self.tampons.file = file;
        self.trous.clear();
        for &i in &trous {
            let (haut, bas) = (self.piece_de[i], self.piece_de[i - self.dims[0]]);
            if haut != bas {
                self.trous.push((bas, haut));
            }
        }

        // Sources : un bloc d'air chauffe sa pièce ; un bloc plein chauffe l'air qui le touche.
        self.puissance_propre.clear();
        self.puissance_propre.resize(n, 0.0);
        for i in 0..n {
            let p = self.blocs[i].puissance;
            if p == 0.0 {
                continue;
            }
            if self.blocs[i].est_air() {
                self.pieces[self.piece_de[i] as usize].puissance += p;
                continue;
            }
            let c = self.coordonnees(i);
            let mut airs = [AUCUNE; 6];
            let mut nombre = 0;
            for d in 0..6 {
                if let Some(j) = self.voisin(i, c, d)
                    && self.blocs[j].est_air()
                {
                    airs[nombre] = self.piece_de[j];
                    nombre += 1;
                }
            }
            // Un foyer chauffe la pièce, pas son conduit ni le dehors derrière le mur (§8.2).
            if matches!(self.blocs[i].souffle, Souffle::Foyer { .. })
                && airs[..nombre].iter().any(|k| !self.pieces[*k as usize].exterieure)
            {
                let mut n = 0;
                for k in 0..nombre {
                    if !self.pieces[airs[k] as usize].exterieure {
                        airs[n] = airs[k];
                        n += 1;
                    }
                }
                nombre = n;
            }
            if nombre == 0 {
                self.puissance_propre[i] += p;
            } else {
                for k in &airs[..nombre] {
                    self.pieces[*k as usize].puissance += p / nombre as f32;
                }
            }
        }

        self.bilan_des_blocs();

        // Soleil et ciel, colonne par colonne, depuis le haut de la zone. Le soleil est pris à la
        // surface du premier bloc opaque : dehors, il réchauffe cette surface (température dite
        // « air-soleil ») ; sous une vitre, il chauffe l'air de la pièce où il tombe. Un bloc opaque
        // tout en haut arrête la colonne (on ne sait pas ce qu'il y a au-dessus, et sa face du dessus,
        // au bord de la zone, n'échange rien) ; une vitre tout en haut laisse passer sa part : le toit
        // d'une serre posé sur la dernière couche chauffe la serre.
        self.soleil.clear();
        self.soleil.resize(n, 0.0);
        self.ciel.clear();
        self.ciel.resize(n, false);
        let haut = ny - 1;
        for z in 0..self.dims[2] {
            for x in 0..self.dims[0] {
                let mut intensite = 1.0f32;
                let mut air_seul = true;
                let mut dernier_air = AUCUNE;
                for y in (0..=haut).rev() {
                    let i = self.indice(x, y, z);
                    let b = self.blocs[i];
                    if b.est_air() {
                        intensite *= b.transparence;
                        if b.transparence < 1.0 {
                            air_seul = false;
                        }
                        dernier_air = self.piece_de[i];
                    } else if b.transparence > 0.0 {
                        self.ciel[i] = air_seul;
                        intensite *= b.transparence;
                        air_seul = false;
                        dernier_air = AUCUNE;
                    } else {
                        self.ciel[i] = air_seul;
                        let part = intensite * b.absorption;
                        match self.pieces.get_mut(dernier_air as usize) {
                            Some(p) if !p.exterieure => p.soleil += part,
                            Some(_) => self.soleil[i] = part,
                            None => {}
                        }
                        break;
                    }
                }
            }
        }
    }

    /// Les six faces du bloc plein `i`, de coordonnées `xyz` : conductance et température de l'autre côté.
    fn faces(&self, i: usize, xyz: [usize; 3], c: &Conditions, t: &[f32]) -> [Option<Face>; 6] {
        let mut faces = [None; 6];
        for (d, face) in faces.iter_mut().enumerate() {
            *face = match self.voisin(i, xyz, d) {
                // Sous le fond : le sol profond s'il y a un bloc plein dessous ; sous une tour ou une
                // île volante, l'air du dehors (O8 a).
                None if d == BAS => {
                    if self.sol_dessous[xyz[0] + self.dims[0] * xyz[2]] {
                        let demi = demi_resistance(&self.blocs[i], t[i], None, c.t_sol);
                        Some(Face {
                            conductance: 1.0 / (demi + R_SOL),
                            t: c.t_sol,
                            piece: AUCUNE,
                        })
                    } else {
                        let demi = demi_resistance(&self.blocs[i], t[i], None, c.t_dehors);
                        Some(Face {
                            conductance: 1.0 / (demi + c.resistance_dehors()),
                            t: c.t_dehors,
                            piece: AUCUNE,
                        })
                    }
                }
                // Ailleurs, le bord de la zone n'échange rien.
                None => None,
                Some(j) => match self.blocs[j].famille {
                    Some(_) => Some(Face {
                        conductance: 1.0
                            / (demi_resistance(&self.blocs[i], t[i], Some(&self.blocs[j]), t[j])
                                + demi_resistance(&self.blocs[j], t[j], Some(&self.blocs[i]), t[i]))
                            .max(R_FACE_MIN),
                        t: t[j],
                        piece: AUCUNE,
                    }),
                    None => {
                        let k = self.piece_de[j];
                        let p = &self.pieces[k as usize];
                        if p.exterieure {
                            let r_dehors = c.resistance_dehors();
                            let mut dehors = c.t_dehors;
                            if d == HAUT {
                                // Température air-soleil : le soleil absorbé à la surface, rendu à l'air.
                                dehors += self.soleil[i] * c.soleil * r_dehors;
                                if self.ciel[i] {
                                    dehors -= c.ecart_ciel;
                                }
                            }
                            let demi = demi_resistance(&self.blocs[i], t[i], None, dehors);
                            Some(Face {
                                conductance: 1.0 / (demi + r_dehors),
                                t: dehors,
                                piece: AUCUNE,
                            })
                        } else {
                            let demi = demi_resistance(&self.blocs[i], t[i], None, p.t);
                            Some(Face {
                                conductance: 1.0 / (demi + R_INTERIEUR),
                                t: p.t,
                                piece: k,
                            })
                        }
                    }
                },
            };
        }
        faces
    }

    /// Avance de `dt_jeu` secondes de jeu. `corps` : position de la tête du joueur, qui chauffe sa pièce.
    pub fn pas(&mut self, c: &Conditions, dt_jeu: f32, corps: Option<[i32; 3]>) {
        let dt = (dt_jeu * SECONDES_REELLES_PAR_SECONDE).max(1e-3);
        let mut tp = std::mem::take(&mut self.tampons);
        tp.ancien.clear();
        tp.ancien.extend_from_slice(&self.t);
        let np = self.pieces.len();
        tp.g_piece.clear();
        tp.g_piece.resize(np, 0.0);
        tp.gt_piece.clear();
        tp.gt_piece.resize(np, 0.0);
        let [nx, ny, nz] = self.dims;
        let mut i = 0;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    if let Some(famille) = self.blocs[i].famille {
                        let faces = self.faces(i, [x, y, z], c, &tp.ancien);
                        let (mut g, mut gt) = (0.0f32, 0.0f32);
                        for f in faces.iter().flatten() {
                            g += f.conductance;
                            gt += f.conductance * f.t;
                            if f.piece != AUCUNE {
                                tp.g_piece[f.piece as usize] += f.conductance;
                                tp.gt_piece[f.piece as usize] += f.conductance * tp.ancien[i];
                            }
                        }
                        let q = self.puissance_propre[i];
                        let inertie = famille.capacite() / dt;
                        let t = (inertie * tp.ancien[i] + gt + q) / (inertie + g);
                        let t = physique(t, c.t_dehors);
                        // La glace ne dépasse pas son plafond : la chaleur en trop la fait fondre,
                        // pourvu que ce qui l'entoure soit au-dessus de 0 °C (une glace bleue à -8 °C
                        // dans un air à -5 °C ne fond pas) ; sous 0 °C, seule la part
                        // `FONTE_SOUS_ZERO` compte. Un écart d'arrondi ne compte pas.
                        let part_fonte = if g > 0.0 && (gt + q) / g > 0.0 {
                            1.0
                        } else {
                            FONTE_SOUS_ZERO
                        };
                        if let (Some(p), Some(_)) = (self.blocs[i].plafond, self.blocs[i].reserve)
                            && t > p + 1e-3
                            && g > 0.0
                            && part_fonte > 0.0
                        {
                            let joules = part_fonte * (t - p) * (inertie + g) * dt;
                            let pos = [0, 1, 2].map(|a| {
                                self.origine[a].saturating_add([x, y, z][a] as i32)
                            });
                            *self.fonte.entry(pos).or_insert(0.0) += joules;
                        }
                        // En miroir, l'eau ne descend pas sous son plancher : le froid en trop la
                        // fait geler, pourvu que ce qui l'entoure soit sous 0 °C.
                        if let (Some(p), Some(_)) = (self.blocs[i].plancher, self.blocs[i].reserve)
                            && t < p - 1e-3
                            && g > 0.0
                            && (gt + q) / g < 0.0
                        {
                            let joules = (p - t) * (inertie + g) * dt;
                            let pos = [0, 1, 2].map(|a| {
                                self.origine[a].saturating_add([x, y, z][a] as i32)
                            });
                            // Une eau gèle par sa surface : seulement sous de l'air (contre-revue
                            // passe 5, P3-M1). Au bord haut de la zone, le dessus n'est pas lu : la
                            // surface compte pour libre.
                            let dessus = self.indice_de([pos[0], pos[1].saturating_add(1), pos[2]]);
                            if dessus.is_none_or(|j| self.blocs[j].est_air()) {
                                *self.gel.entry(pos).or_insert(0.0) += joules;
                            }
                        }
                        self.t[i] = self.blocs[i].borne(t);
                    }
                    i += 1;
                }
            }
        }
        let piece_corps = corps
            .and_then(|p| self.indice_de(p))
            .map(|i| self.piece_de[i])
            .unwrap_or(AUCUNE);
        self.fuites_des_trous(c.t_dehors, &mut tp.g_piece, &mut tp.gt_piece);
        for (k, p) in self.pieces.iter_mut().enumerate() {
            if p.exterieure {
                p.t = c.t_dehors;
                continue;
            }
            let corps = if k as u32 == piece_corps {
                PUISSANCE_CORPS
            } else {
                0.0
            };
            let inertie = C_AIR * p.volume as f32 / dt;
            let apport = p.puissance + p.soleil * c.soleil + corps;
            let t = (inertie * p.t + tp.gt_piece[k] + apport) / (inertie + tp.g_piece[k]);
            p.t = physique(t, c.t_dehors);
        }
        self.tampons = tp;
        self.recopier_air(1.0 - (-dt_jeu / MELANGE_DEHORS).exp());
    }

    /// La chaleur absorbée par chaque bloc de glace depuis le dernier appel, en joules, et sa réserve
    /// de froid entière. Une position paraît une fois par appel.
    pub fn prendre_fonte(&mut self) -> Vec<([i32; 3], f32, f32)> {
        let table = std::mem::take(&mut self.fonte);
        self.avec_reserve(table)
    }

    /// Joint à chaque position notée la réserve de son bloc ; un bloc qui n'en a plus est oublié.
    fn avec_reserve(&self, table: HashMap<[i32; 3], f32>) -> Vec<([i32; 3], f32, f32)> {
        table
            .into_iter()
            .filter_map(|(pos, j)| {
                let reserve = self.indice_de(pos).and_then(|i| self.blocs[i].reserve)?;
                Some((pos, j, reserve))
            })
            .collect()
    }

    /// Le froid perdu par chaque bloc d'eau depuis le dernier appel, en joules, et le froid qu'il lui
    /// faut perdre pour geler.
    pub fn prendre_gel(&mut self) -> Vec<([i32; 3], f32, f32)> {
        let table = std::mem::take(&mut self.gel);
        self.avec_reserve(table)
    }

    /// Avance la zone d'une longue durée (une nuit de sommeil, en secondes de jeu) en quelques pas :
    /// au réveil, les murs ont refroidi ou se sont chauffés comme si le joueur avait veillé. Chaque
    /// pas est implicite, donc stable quelle que soit sa durée ; au plus trente pas d'une minute de
    /// jeu ou plus. `corps` : la tête du joueur endormi, qui chauffe toujours sa pièce.
    pub fn avancer_longtemps(
        &mut self,
        c: &Conditions,
        secondes_de_jeu: f32,
        corps: Option<[i32; 3]>,
    ) {
        if !secondes_de_jeu.is_finite() || secondes_de_jeu <= 0.0 {
            return;
        }
        let pas = (secondes_de_jeu / PAS_LONG)
            .ceil()
            .clamp(1.0, PAS_LONGS_MAX as f32) as u32;
        let dt = secondes_de_jeu / pas as f32;
        for _ in 0..pas {
            self.pas(c, dt, corps);
        }
    }

    /// Donne à chaque case d'air la température de sa pièce, pour la garder au prochain reclassement.
    /// Les cases d'un volume ouvert sur le dehors n'y vont que de la part `melange` : une pièce dont
    /// on ouvre la porte un instant garde l'essentiel de sa chaleur quand on la referme.
    fn recopier_air(&mut self, melange: f32) {
        for i in 0..self.t.len() {
            if let Some(p) = self.pieces.get(self.piece_de[i] as usize) {
                let part = if p.exterieure { melange } else { 1.0 };
                self.t[i] += part * (p.t - self.t[i]);
            }
        }
    }

    /// Cherche l'état d'équilibre de toute la zone (Gauss-Seidel sur-relaxé).
    pub fn equilibre(&mut self, c: &Conditions, iterations: u32) {
        self.equilibre_partiel(c, iterations);
    }

    /// Fait `iterations` itérations de mise à l'équilibre et dit si la zone a convergé. L'état vit
    /// tout entier dans la zone : `n` appels de `k` itérations mènent exactement au même état qu'un
    /// appel de `n × k`, ce qui permet d'étaler la mise à l'équilibre sur plusieurs secondes.
    pub fn equilibre_partiel(&mut self, c: &Conditions, iterations: u32) -> bool {
        let mut tp = std::mem::take(&mut self.tampons);
        let np = self.pieces.len();
        tp.g_piece.clear();
        tp.g_piece.resize(np, 0.0);
        tp.gt_piece.clear();
        tp.gt_piece.resize(np, 0.0);
        for p in self.pieces.iter_mut().filter(|p| p.exterieure) {
            p.t = c.t_dehors;
        }
        let [nx, ny, nz] = self.dims;
        for _ in 0..iterations {
            tp.g_piece.iter_mut().for_each(|g| *g = 0.0);
            tp.gt_piece.iter_mut().for_each(|g| *g = 0.0);
            let mut ecart = 0.0f32;
            let mut i = 0;
            for z in 0..nz {
                for y in 0..ny {
                    for x in 0..nx {
                        if !self.blocs[i].est_air() {
                            let faces = self.faces(i, [x, y, z], c, &self.t);
                            let (mut g, mut gt) = (0.0f32, 0.0f32);
                            for f in faces.iter().flatten() {
                                g += f.conductance;
                                gt += f.conductance * f.t;
                            }
                            if self.blocs[i].fixe.is_none() && g > 0.0 {
                                let cible = (gt + self.puissance_propre[i]) / g;
                                let t = self.t[i] + OMEGA * (cible - self.t[i]);
                                // Bornée à chaque itération : la sur-relaxation ne peut pas emporter
                                // un mur au-delà de la plage physique, et l'itération reste contractante.
                                let t = self.blocs[i].borne(physique(t, c.t_dehors));
                                ecart = ecart.max((t - self.t[i]).abs());
                                self.t[i] = t;
                            }
                            for f in faces.iter().flatten().filter(|f| f.piece != AUCUNE) {
                                tp.g_piece[f.piece as usize] += f.conductance;
                                tp.gt_piece[f.piece as usize] += f.conductance * self.t[i];
                            }
                        }
                        i += 1;
                    }
                }
            }
            self.fuites_des_trous(c.t_dehors, &mut tp.g_piece, &mut tp.gt_piece);
            for (k, p) in self.pieces.iter_mut().enumerate() {
                if !p.exterieure && tp.g_piece[k] > 0.0 {
                    let t = (tp.gt_piece[k] + p.puissance + p.soleil * c.soleil) / tp.g_piece[k];
                    let t = physique(t, c.t_dehors);
                    ecart = ecart.max((t - p.t).abs());
                    p.t = t;
                }
            }
            // Un écart non fini (valeur folle remplacée) ne compte pas pour convergé.
            self.ecart_equilibre = if ecart.is_finite() {
                ecart
            } else {
                f32::INFINITY
            };
        }
        self.tampons = tp;
        self.recopier_air(1.0);
        self.a_converge()
    }

    // ------------------------------------------------------------ qualité de l'air (§8.4, lot C)

    /// Les volumes d'air que touche la case `i` : la sienne si c'est de l'air, sinon ceux de ses
    /// six voisines d'air (sans doublon). Au plus six.
    fn pieces_touchees(&self, i: usize) -> ([u32; 6], usize) {
        let mut airs = [AUCUNE; 6];
        let mut nombre = 0;
        if self.blocs[i].est_air() {
            airs[0] = self.piece_de[i];
            return (airs, 1);
        }
        let c = self.coordonnees(i);
        for d in 0..6 {
            if let Some(j) = self.voisin(i, c, d)
                && self.blocs[j].est_air()
                && !airs[..nombre].contains(&self.piece_de[j])
            {
                airs[nombre] = self.piece_de[j];
                nombre += 1;
            }
        }
        (airs, nombre)
    }

    /// Un foyer en `i` a-t-il un conduit vers le ciel ? La case juste au-dessus est de l'air qui
    /// monte jusqu'au dehors (§8.2 : « conduit vers le ciel obligatoire »). Un conduit ouvert sur la
    /// pièce ouvrirait la pièce : il faut le murer.
    fn a_un_conduit(&self, i: usize) -> bool {
        let c = self.coordonnees(i);
        self.voisin(i, c, HAUT)
            .filter(|&j| self.blocs[j].est_air())
            .and_then(|j| self.pieces.get(self.piece_de[j] as usize))
            .is_some_and(|p| p.exterieure)
    }

    /// Feux, foyers sans conduit et grilles, pièce par pièce ; plantes et occupants notés par le jeu
    /// à leur dernière lecture. Appelé par chaque reclassement.
    fn bilan_des_blocs(&mut self) {
        for k in 0..self.trous.len() {
            let (bas, haut) = self.trous[k];
            for (a, b) in [(bas, haut), (haut, bas)] {
                if self.pieces[a as usize].close() && !self.pieces[b as usize].close() {
                    self.pieces[a as usize].bilan.grilles += 1;
                }
            }
        }
        for i in 0..self.blocs.len() {
            let (conso, etouffe) = match self.blocs[i].souffle {
                Souffle::Feu { conso, etouffe } => (conso, etouffe),
                Souffle::Foyer { sans_conduit } if !self.a_un_conduit(i) => (sans_conduit, true),
                Souffle::Grille => {
                    // Une grille aère les pièces closes qu'elle sépare de l'air libre (dehors, grotte).
                    let (airs, n) = self.pieces_touchees(i);
                    let libre = airs[..n].iter().any(|k| !self.pieces[*k as usize].close());
                    if libre {
                        for k in &airs[..n] {
                            self.pieces[*k as usize].bilan.grilles += 1;
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            if conso == 0.0 {
                continue;
            }
            let (airs, n) = self.pieces_touchees(i);
            for k in &airs[..n] {
                let b = &mut self.pieces[*k as usize].bilan;
                if etouffe {
                    b.feux += conso / n as f32;
                } else {
                    b.feux_tenaces += conso / n as f32;
                }
            }
        }
        for (pos, production) in std::mem::take(&mut self.plantes_notees) {
            if let Some(i) = self.indice_de(pos) {
                let (airs, n) = self.pieces_touchees(i);
                for k in &airs[..n] {
                    self.pieces[*k as usize].bilan.plantes += production / n as f32;
                }
            }
            self.plantes_notees.push((pos, production));
        }
        for pos in std::mem::take(&mut self.occupants_notes) {
            if let Some(k) = self.indice_de(pos).and_then(|i| self.blocs[i].est_air().then_some(self.piece_de[i])) {
                self.pieces[k as usize].bilan.occupants += 1;
            }
            self.occupants_notes.push(pos);
        }
    }

    /// L'air du lieu, à découvert : celui du dehors de la zone.
    pub fn fixer_air_dehors(&mut self, air: f32) {
        let air = if air.is_finite() { air.clamp(0.0, 100.0) } else { 100.0 };
        self.air_dehors = air;
        for p in self.pieces.iter_mut().filter(|p| !p.close()) {
            p.air = air;
        }
    }

    /// Une zone qu'on vient de lire part de l'air du lieu partout, pièces closes comprises : une
    /// pièce close de l'End part de 0 % (§8.4). Le jeu y remet ensuite l'air gardé des pièces
    /// (`fixer_air_piece`).
    pub fn initialiser_air(&mut self, air: f32) {
        self.fixer_air_dehors(air);
        let air = self.air_dehors;
        self.qa.iter_mut().for_each(|q| *q = air);
        for p in self.pieces.iter_mut() {
            p.air = air;
        }
    }

    /// Avance l'air des pièces closes de `minutes` (minutes de jeu).
    pub fn pas_air(&mut self, minutes: f32) {
        self.pas_air_sauf(minutes, &[]);
    }

    /// Comme `pas_air`, sans toucher aux pièces `figees` : une autre zone les a déjà fait avancer
    /// (deux joueurs dans la même pièce, revue F3). Les cases d'un volume ouvert ne vont vers l'air
    /// du dehors que peu à peu, comme la chaleur : une porte ouverte un instant ne vide pas la pièce.
    pub fn pas_air_sauf(&mut self, minutes: f32, figees: &[u32]) {
        let dehors = self.air_dehors;
        for (k, p) in self.pieces.iter_mut().enumerate() {
            if !p.close() {
                p.air = dehors;
            } else if !figees.contains(&(k as u32)) {
                p.air = qualite::air_apres(p.air, p.volume, &p.bilan, dehors, minutes);
            }
        }
        let melange = if minutes.is_finite() && minutes > 0.0 {
            1.0 - (-minutes * 60.0 / MELANGE_DEHORS).exp()
        } else {
            0.0
        };
        for i in 0..self.qa.len() {
            if let Some(p) = self.pieces.get(self.piece_de[i] as usize) {
                if p.close() {
                    self.qa[i] = p.air;
                } else {
                    self.qa[i] += melange * (dehors - self.qa[i]);
                }
            }
        }
    }

    /// L'air du dehors que la zone connaît (air du lieu).
    pub fn air_dehors(&self) -> f32 {
        self.air_dehors
    }

    /// Les cases d'air des pièces closes, avec leur pièce : ce que le jeu garde et partage.
    pub fn cases_closes(&self) -> Vec<(u32, [i32; 3])> {
        (0..self.blocs.len())
            .filter(|&i| self.pieces.get(self.piece_de[i] as usize).is_some_and(Piece::close))
            .map(|i| (self.piece_de[i], self.position(i)))
            .collect()
    }

    /// Les cases de la zone qui ne sont pas l'air d'une pièce close (murs, dehors, grottes).
    pub fn cases_hors_pieces_closes(&self) -> Vec<[i32; 3]> {
        (0..self.blocs.len())
            .filter(|&i| !self.pieces.get(self.piece_de[i] as usize).is_some_and(Piece::close))
            .map(|i| self.position(i))
            .collect()
    }

    /// L'air de la pièce `k`.
    pub fn air_piece(&self, k: u32) -> Option<f32> {
        self.pieces.get(k as usize).map(|p| p.air)
    }

    /// Donne à la pièce close `k` l'air `air` (repris d'une zone retirée, ou d'une autre zone).
    pub fn fixer_air_piece(&mut self, k: u32, air: f32) {
        if !air.is_finite() {
            return;
        }
        let Some(p) = self.pieces.get_mut(k as usize).filter(|p| p.close()) else { return };
        p.air = air.clamp(0.0, 100.0);
        for i in 0..self.qa.len() {
            if self.piece_de[i] == k {
                self.qa[i] = p.air;
            }
        }
    }

    /// Les plantes qui touchent une pièce close : le jeu dit lesquelles sont éclairées
    /// (`noter_plantes`).
    /// Au plus `PLANTES_MAX` : une pièce tapissée de mousse ne fait pas lire mille lumières (S7).
    pub fn plantes_des_pieces(&self) -> Vec<[i32; 3]> {
        (0..self.blocs.len())
            .filter(|&i| matches!(self.blocs[i].souffle, Souffle::Plante { .. }))
            .filter(|&i| {
                let (airs, n) = self.pieces_touchees(i);
                airs[..n].iter().any(|k| self.pieces[*k as usize].close())
            })
            .take(PLANTES_MAX)
            .map(|i| self.position(i))
            .collect()
    }

    /// Les plantes éclairées : elles refont l'air des pièces qu'elles touchent.
    pub fn noter_plantes(&mut self, eclairees: &[[i32; 3]]) {
        for p in self.pieces.iter_mut() {
            p.bilan.plantes = 0.0;
        }
        self.plantes_notees.clear();
        for &pos in eclairees {
            let Some(i) = self.indice_de(pos) else { continue };
            let Souffle::Plante { production } = self.blocs[i].souffle else { continue };
            let (airs, n) = self.pieces_touchees(i);
            for k in &airs[..n] {
                self.pieces[*k as usize].bilan.plantes += production / n as f32;
            }
            self.plantes_notees.push((pos, production));
        }
    }

    /// Les têtes des joueurs et des bêtes qui respirent dans la zone.
    pub fn noter_occupants(&mut self, tetes: &[[i32; 3]]) {
        for p in self.pieces.iter_mut() {
            p.bilan.occupants = 0;
        }
        self.occupants_notes.clear();
        for &pos in tetes {
            let Some(i) = self.indice_de(pos) else { continue };
            if self.blocs[i].est_air() {
                let k = self.piece_de[i] as usize;
                self.pieces[k].bilan.occupants += 1;
                self.occupants_notes.push(pos);
            }
        }
    }

    /// Plantes à `rayon` blocs au plus de `centre` (boîte), pour l'air du lieu.
    pub fn plantes_autour(&self, centre: [i32; 3], rayon: i32) -> u32 {
        let mut n = 0;
        for dx in -rayon..=rayon {
            for dy in -rayon..=rayon {
                for dz in -rayon..=rayon {
                    let p = [centre[0].saturating_add(dx), centre[1].saturating_add(dy), centre[2].saturating_add(dz)];
                    if let Some(i) = self.indice_de(p)
                        && matches!(self.blocs[i].souffle, Souffle::Plante { .. })
                    {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Les feux qui s'étouffent : feux de camp, torches, bougies, fours et foyers allumés qui
    /// touchent une pièce close et dont tout l'air clos qu'ils touchent est sous 30 % (§8.4). Un feu
    /// qui ne touche que l'air libre ne s'étouffe pas, même dans l'End (revue F16, S11).
    pub fn feux_etouffes(&self) -> Vec<[i32; 3]> {
        (0..self.blocs.len())
            .filter(|&i| {
                matches!(self.blocs[i].souffle, Souffle::Feu { etouffe: true, .. } | Souffle::Foyer { .. })
            })
            .filter(|&i| {
                let (airs, n) = self.pieces_touchees(i);
                let closes = || airs[..n].iter().map(|k| &self.pieces[*k as usize]).filter(|p| p.close());
                closes().next().is_some() && closes().all(|p| p.air < qualite::SEUIL_FEUX)
            })
            .map(|i| self.position(i))
            .collect()
    }

    /// Une bouteille d'air ouverte dans la pièce close de `pos` : son air monte de `points`, sans
    /// dépasser 100 %. Rend le volume de la pièce, `None` hors d'une pièce close.
    pub fn ajouter_air(&mut self, pos: [i32; 3], points: f32) -> Option<u32> {
        let i = self.indice_de(pos)?;
        let k = *self.piece_de.get(i)? as usize;
        let p = self.pieces.get_mut(k).filter(|p| p.close())?;
        if points.is_finite() {
            p.air = (p.air + points).clamp(0.0, 100.0);
        }
        let volume = p.volume;
        self.pas_air(0.0);
        Some(volume)
    }

    /// Le foyer en `pos` a-t-il un conduit vers le ciel ? `None` hors de la zone.
    pub fn conduit(&self, pos: [i32; 3]) -> Option<bool> {
        self.indice_de(pos).map(|i| self.a_un_conduit(i))
    }

    /// La pièce que chauffe le foyer en `pos` : le volume des pièces closes (pour la chaleur) qu'il
    /// touche, `None` s'il n'en touche aucune (revue E11 : le dire au joueur).
    pub fn piece_chauffee(&self, pos: [i32; 3]) -> Option<u32> {
        let i = self.indice_de(pos)?;
        let (airs, n) = self.pieces_touchees(i);
        let v: u32 = airs[..n]
            .iter()
            .map(|k| &self.pieces[*k as usize])
            .filter(|p| !p.exterieure)
            .map(|p| p.volume)
            .sum();
        (v > 0).then_some(v)
    }

    /// Le foyer en `pos` s'est éteint (nuit sautée, combustible fini) : il ne chauffe plus.
    pub fn eteindre(&mut self, pos: [i32; 3]) {
        let Some(i) = self.indice_de(pos) else { return };
        let b = &mut self.blocs[i];
        if b.puissance == 0.0 && b.souffle == Souffle::Rien {
            return;
        }
        b.puissance = 0.0;
        b.rayonnement = None;
        b.souffle = Souffle::Rien;
        self.reclasser();
    }

    /// Une nuit sautée de `secondes` de jeu, minute par minute (revue F5) : les murs, l'air des
    /// pièces si `air`, et les foyers qui s'éteignent quand leur combustible finit (`restes` : leur
    /// position et les secondes de feu qui leur restent). Les feux étouffés ne brûlent plus l'air
    /// sous 30 % (`air::air_apres`).
    pub fn nuit(
        &mut self,
        c: &Conditions,
        secondes: f32,
        corps: Option<[i32; 3]>,
        air: bool,
        restes: &[([i32; 3], f32)],
    ) {
        if !secondes.is_finite() || secondes <= 0.0 {
            return;
        }
        let pas = (secondes / PAS_LONG).ceil().clamp(1.0, PAS_LONGS_MAX as f32) as u32;
        let dt = secondes / pas as f32;
        let mut ecoule = 0.0;
        let mut eteints = vec![false; restes.len()];
        for _ in 0..pas {
            self.pas(c, dt, corps);
            if air {
                self.pas_air(dt / 60.0);
            }
            ecoule += dt;
            for (k, (pos, reste)) in restes.iter().enumerate() {
                if !eteints[k] && *reste <= ecoule {
                    eteints[k] = true;
                    self.eteindre(*pos);
                }
            }
        }
    }

    /// Les foyers allumés de la zone (cheminée, poêle) : le jeu suit leur combustible.
    pub fn foyers_allumes(&self) -> Vec<[i32; 3]> {
        (0..self.blocs.len())
            .filter(|&i| matches!(self.blocs[i].souffle, Souffle::Foyer { .. }))
            .map(|i| self.position(i))
            .collect()
    }

    /// Sources qui rayonnent autour de `centre` (la tête du joueur), lues dans la zone sans relire le
    /// monde : boîte de -6 à 6 blocs à l'horizontale, de -3 à 4 en hauteur ; une source hors de
    /// portée ne compte pas ; au plus 24 rayons, vers les plus proches. Le booléen dit si un feu
    /// (effet > 4 °C) est à 3 blocs au plus, sans bloc entre (séchage). `None` si la boîte sort de la
    /// zone : le jeu lit alors le monde comme avant. `t_amb` décide si la glace rayonne du froid.
    pub fn sources_vues(&self, centre: [i32; 3], t_amb: f32) -> Option<(Vec<SourceVue>, bool)> {
        let (bas, haut) = BOITE_SOURCES;
        let coin_bas = [0, 1, 2].map(|a| centre[a].checked_add(bas[a]));
        let coin_haut = [0, 1, 2].map(|a| centre[a].checked_add(haut[a]));
        let coin_bas = [coin_bas[0]?, coin_bas[1]?, coin_bas[2]?];
        let coin_haut = [coin_haut[0]?, coin_haut[1]?, coin_haut[2]?];
        // La zone est une boîte : si ses deux coins y sont, toute la boîte de recherche y est.
        self.indice_de(coin_bas)?;
        self.indice_de(coin_haut)?;
        let glace_froide = t_amb > 1.0;
        let mut candidates: Vec<([i32; 3], f32, f32, f32)> = Vec::new();
        for dx in bas[0]..=haut[0] {
            for dy in bas[1]..=haut[1] {
                for dz in bas[2]..=haut[2] {
                    let p = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                    let Some(i) = self.indice_de(p) else {
                        continue;
                    };
                    let b = &self.blocs[i];
                    let Some((effet, portee)) = b.rayonnement else {
                        continue;
                    };
                    // La glace ne rayonne du froid que dans un air au-dessus du gel : l'hiver, un
                    // igloo de glace ne refroidit pas son habitant en plus du froid de l'air.
                    if b.famille == Some(Famille::Glace) && !glace_froide {
                        continue;
                    }
                    let distance = ((dx * dx + dy * dy + dz * dz) as f32).sqrt();
                    // Hors de portée, une source ne compte pas : pas de rayon à lancer (G-C3).
                    if distance < portee {
                        candidates.push((p, effet, portee, distance));
                    }
                }
            }
        }
        candidates.sort_by(|a, b| a.3.total_cmp(&b.3));
        let mut vues = Vec::with_capacity(candidates.len().min(RAYONS_MAX));
        let mut feu_proche = false;
        for (p, effet, portee, distance) in candidates.into_iter().take(RAYONS_MAX) {
            let blocs_interposes = self.blocs_entre(p, centre);
            if effet > 4.0 && distance <= 3.0 && blocs_interposes == 0 {
                feu_proche = true;
            }
            vues.push(SourceVue {
                effet,
                portee,
                distance,
                blocs_interposes,
            });
        }
        Some((vues, feu_proche))
    }

    /// Blocs qui arrêtent le rayonnement sur le segment source → joueur, source et joueur exclus,
    /// comptés jusqu'à 3 : même tracé que l'ancienne lecture du monde. Le verre clair laisse passer
    /// le rayonnement (on se chauffe derrière une vitre) ; l'eau et la lave, que l'air traverse dans
    /// le jeu, ne comptaient pas non plus.
    fn blocs_entre(&self, source: [i32; 3], joueur: [i32; 3]) -> u32 {
        let d = [0, 1, 2].map(|a| joueur[a] - source[a]);
        let pas = d.iter().map(|c| c.abs()).max().unwrap_or(0) * 2;
        let mut precedent = source;
        let mut pleins = 0;
        for k in 1..pas {
            let f = k as f32 / pas as f32;
            let p = [0, 1, 2].map(|a| (source[a] as f32 + 0.5 + d[a] as f32 * f).floor() as i32);
            if p == precedent || p == joueur {
                continue;
            }
            precedent = p;
            if self
                .indice_de(p)
                .is_some_and(|i| arrete_le_rayonnement(&self.blocs[i]))
            {
                pleins += 1;
                if pleins >= 3 {
                    break;
                }
            }
        }
        pleins
    }
}

/// Résistance entre le cœur d'un bloc plein et sa face (m²·K/W) : la moitié de celle du bloc. Une
/// glace qui fond est à son plafond côté face chaude (`t_voisin > p`) : sa face qui fond reste à
/// son plafond sans demi-bloc de glace à traverser (revue « frigo »). Contre un voisin plus froid
/// ou égal à `p` (`t_voisin <= p`), cette face ne fond pas et garde son demi-bloc, ce qui garantit
/// la monotonie et la convergence de `equilibre_partiel` même en mur d'hiver (contre-revue FR-M1).
/// Contre une autre glace (`autre`), elle garde son demi-bloc (revue « frigo », B1).
fn demi_resistance(b: &Bloc, t: f32, autre: Option<&Bloc>, t_voisin: f32) -> f32 {
    let contre_glace = autre.is_some_and(|a| a.famille == Some(Famille::Glace));
    match (b.famille, b.plafond, b.reserve) {
        (Some(_), Some(p), Some(_)) if t >= p - 0.01 && !contre_glace && t_voisin > p => 0.0,
        (Some(f), _, _) => f.resistance() / 2.0,
        (None, _, _) => 0.0,
    }
}

/// Le bloc arrête le rayonnement d'une source : un bloc plein, sauf le verre clair, l'eau et la lave.
/// Le verre teinté, opaque, arrête comme un mur.
fn arrete_le_rayonnement(b: &Bloc) -> bool {
    match b.famille {
        None | Some(Famille::Eau) | Some(Famille::Lave) => false,
        Some(Famille::Verre) => b.transparence == 0.0,
        Some(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un monde écrit à la main : une fonction de la position.
    struct Monde<F: Fn([i32; 3]) -> Bloc>(F);

    impl<F: Fn([i32; 3]) -> Bloc> LecteurThermique for Monde<F> {
        fn bloc(&self, pos: [i32; 3]) -> Option<Bloc> {
            Some((self.0)(pos))
        }
    }

    fn b(nom: &str) -> Bloc {
        if nom == "air" {
            Bloc::AIR
        } else {
            bloc_du_nom(nom, false, true, 1)
        }
    }

    const DIMS: [usize; 3] = [15, 13, 15];
    const ORIGINE: [i32; 3] = [-7, -4, -7];
    /// Tête du joueur, au centre de la pièce.
    const TETE: [i32; 3] = [0, 1, 0];

    /// Une maison : sol de terre sous y = 0, pièce d'air de `min` à `max` (inclus), murs de `mur`
    /// d'épaisseur 1, plus `doublure` à l'extérieur si donnée, et `toit` au-dessus.
    fn maison(
        mur: &'static str,
        doublure: Option<&'static str>,
        toit: &'static str,
    ) -> impl Fn([i32; 3]) -> Bloc {
        move |p: [i32; 3]| {
            let (min, max) = ([-2, 0, -2], [2, 2, 2]);
            let dedans = (0..3).all(|a| p[a] >= min[a] && p[a] <= max[a]);
            let distance = (0..3)
                .map(|a| (min[a] - p[a]).max(p[a] - max[a]).max(0))
                .max()
                .unwrap_or(0);
            if p[1] < 0 {
                return b("dirt");
            }
            if dedans {
                return Bloc::AIR;
            }
            if distance == 1
                && p[1] == max[1] + 1
                && (0..3)
                    .filter(|&a| a != 1)
                    .all(|a| p[a] >= min[a] - 1 && p[a] <= max[a] + 1)
            {
                return b(toit);
            }
            if distance == 1 {
                return b(mur);
            }
            if distance == 2
                && p[1] <= max[1] + 1
                && let Some(d) = doublure
            {
                return b(d);
            }
            Bloc::AIR
        }
    }

    fn zone(monde: impl Fn([i32; 3]) -> Bloc, c: &Conditions) -> Zone {
        Zone::lire(ORIGINE, DIMS, &Monde(monde), c)
    }

    fn avec_feu(monde: impl Fn([i32; 3]) -> Bloc) -> impl Fn([i32; 3]) -> Bloc {
        move |p| {
            if p == [1, 0, 1] {
                b("campfire")
            } else {
                monde(p)
            }
        }
    }

    /// Tableau des maisons de référence, pour régler les valeurs :
    /// `cargo test --lib tableau_des_maisons -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn tableau_des_maisons() {
        let hiver = Conditions::calmes(0.0, 10.0);
        let ete = Conditions {
            soleil: 400.0,
            ecart_ciel: 4.0,
            ..Conditions::calmes(25.0, 11.0)
        };
        for (nom, mur) in [
            ("pierre", "stone"),
            ("bois", "oak_planks"),
            ("laine", "white_wool"),
            ("brique", "bricks"),
        ] {
            let sans = zone(maison(mur, None, mur), &hiver).air_a(TETE).unwrap().t;
            let feu = zone(avec_feu(maison(mur, None, mur)), &hiver)
                .air_a(TETE)
                .unwrap()
                .t;
            let soleil = zone(maison(mur, None, mur), &ete).air_a(TETE).unwrap().t;
            println!(
                "{nom:8} hiver 0 °C sans feu {sans:5.1}, avec feu de camp {feu:5.1} ; été 25 °C au soleil {soleil:5.1}"
            );
        }
    }

    /// Coût d'une zone de jeu (25 × 19 × 25), hors lecture des blocs :
    /// `cargo test --release --lib cout_d_une_zone -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cout_d_une_zone() {
        let c = Conditions {
            vent_kmh: 15.0,
            soleil: 300.0,
            ecart_ciel: 4.0,
            ..Conditions::calmes(5.0, 11.0)
        };
        let debut = std::time::Instant::now();
        let mut z = Zone::lire(
            [-12, -6, -12],
            [25, 19, 25],
            &Monde(avec_feu(maison("stone", Some("white_wool"), "oak_planks"))),
            &c,
        );
        let lecture = debut.elapsed();
        let debut = std::time::Instant::now();
        for _ in 0..100 {
            z.pas(&c, 1.0, Some(TETE));
        }
        let pas = debut.elapsed() / 100;
        let debut = std::time::Instant::now();
        let lecteur = Monde(avec_feu(maison("stone", Some("white_wool"), "oak_planks")));
        for k in 1..=10 {
            z.recentrer([-12 + k * 5, -6, -12], &lecteur, &c);
        }
        let recentrage = debut.elapsed() / 10;
        println!(
            "mise à l'équilibre {lecture:?}, un pas {pas:?}, un recentrage de 5 blocs {recentrage:?}"
        );
    }

    /// La zone de jeu (25 × 19 × 25) et ses conditions, celles de `cout_d_une_zone`.
    fn zone_de_jeu() -> (Conditions, Monde<impl Fn([i32; 3]) -> Bloc>) {
        let c = Conditions {
            vent_kmh: 15.0,
            soleil: 300.0,
            ecart_ciel: 4.0,
            ..Conditions::calmes(5.0, 11.0)
        };
        (
            c,
            Monde(avec_feu(maison("stone", Some("white_wool"), "oak_planks"))),
        )
    }

    #[test]
    fn equilibre_150_sur_la_zone_de_jeu_reste_juste() {
        // O2 : les voisins par décalage d'indice et les tampons réutilisés ne changent pas le calcul.
        // 28,749187 °C est la pièce de la zone de jeu après `lire` ; la version d'avant O2 rend la
        // même empreinte, au bit près, sur la zone de jeu à toit de verre (pas et recentrage compris).
        let (c, lecteur) = zone_de_jeu();
        let mut z = Zone::lire([-12, -6, -12], [25, 19, 25], &lecteur, &c);
        let piece = z.air_a(TETE).unwrap();
        assert!(piece.piece);
        assert!((piece.t - 28.749187).abs() < 1e-3, "pièce {}", piece.t);
        // 150 itérations suffisent : 600 de plus ne bougent plus rien de sensible.
        assert!(z.a_converge(), "écart {}", z.ecart_equilibre);
        z.equilibre(&c, 600);
        assert!((z.air_a(TETE).unwrap().t - piece.t).abs() < 0.05);
        // Les tampons servent d'un pas à l'autre sans grandir : aucune réallocation.
        z.pas(&c, 1.0, Some(TETE));
        let capacite = z.tampons.ancien.capacity();
        for _ in 0..10 {
            z.pas(&c, 1.0, Some(TETE));
        }
        assert_eq!(z.tampons.ancien.capacity(), capacite);
    }

    #[test]
    fn une_cabane_chauffee_reste_dans_la_plage_physique() {
        // Point 8 : cabane de laine de 2 × 2 × 2 blocs d'air, feu de camp dedans, été chaud. Sans
        // borne, l'équilibre y stocke plus de 200 °C.
        let cabane = |p: [i32; 3]| {
            let air = (0..3).all(|a| p[a] >= [0, 0, 0][a] && p[a] <= [1, 1, 1][a]);
            let coque = (0..3).all(|a| p[a] >= [-1, -1, -1][a] && p[a] <= [2, 2, 2][a]);
            if p == [1, 0, 1] {
                b("campfire")
            } else if air {
                Bloc::AIR
            } else if coque {
                b("white_wool")
            } else if p[1] < 0 {
                b("dirt")
            } else {
                Bloc::AIR
            }
        };
        let c = Conditions::calmes(30.0, 15.0);
        let mut z = zone(cabane, &c);
        let air = z.air_a([0, 1, 0]).unwrap();
        assert!(air.piece);
        let dans_la_plage = |z: &Zone| {
            z.t.iter()
                .chain(z.pieces.iter().map(|p| &p.t))
                .all(|t| (T_INTERNE_MIN..=T_INTERNE_MAX).contains(t))
        };
        assert!(dans_la_plage(&z));
        assert_eq!(air.t, T_INTERNE_MAX, "la pièce bute sur la borne : {}", air.t);
        // La sur-relaxation ne diverge pas : l'écart d'une itération finit par s'éteindre.
        assert!(z.equilibre_partiel(&c, 500), "écart {}", z.ecart_equilibre);
        assert!(dans_la_plage(&z));
        // Et le pas reste dans la plage, lui aussi.
        for _ in 0..50 {
            z.pas(&c, 5.0, None);
        }
        assert!(dans_la_plage(&z));
    }

    #[test]
    fn l_equilibre_par_paquets_rejoint_l_equilibre_d_un_coup() {
        // O5 : 25 itérations à l'arrivée, puis 25 par seconde, donnent exactement l'état de 150 d'un coup.
        let (c, lecteur) = zone_de_jeu();
        let entier = Zone::lire([-12, -6, -12], [25, 19, 25], &lecteur, &c);
        let mut paquets = Zone::lire_partiel([-12, -6, -12], [25, 19, 25], &lecteur, &c, 25);
        let mut convergee = paquets.a_converge();
        assert!(!convergee, "25 itérations ne suffisent pas à converger");
        for _ in 0..5 {
            convergee = paquets.equilibre_partiel(&c, 25);
        }
        assert!(convergee);
        assert_eq!(paquets.t, entier.t);
        assert_eq!(paquets.air_a(TETE), entier.air_a(TETE));
        // Un bloc posé relance le calcul : la zone n'est plus dite à l'équilibre.
        let mut z = entier;
        z.relire_tranche(0, &Monde(|_| b("stone")));
        assert!(!z.a_converge());
    }

    #[test]
    fn une_tour_ne_touche_pas_un_sol_fantome() {
        // O8 a : une pièce de pierre posée sur une dalle ; la zone commence à la dalle. Sous la
        // dalle, de la terre (maison au sol) ou du vide (tour, île volante).
        let pose = |sol: bool| {
            move |p: [i32; 3]| {
                if p[1] == -1 && p[0].abs() <= 3 && p[2].abs() <= 3 {
                    b("stone")
                } else if p[1] < -1 {
                    if sol { b("dirt") } else { Bloc::AIR }
                } else {
                    maison("stone", None, "stone")(p)
                }
            }
        };
        let c = Conditions::calmes(-10.0, 15.0);
        let origine = [-7, -1, -7];
        let au_sol = Zone::lire(origine, DIMS, &Monde(pose(true)), &c);
        let tour = Zone::lire(origine, DIMS, &Monde(pose(false)), &c);
        let (t_sol, t_tour) = (au_sol.air_a(TETE).unwrap(), tour.air_a(TETE).unwrap());
        assert!(t_sol.piece && t_tour.piece);
        // Sans source ni soleil, une pièce entourée d'air à -10 °C est à -10 °C.
        assert!((t_tour.t + 10.0).abs() < 0.1, "tour : {}", t_tour.t);
        assert!(t_sol.t > t_tour.t + 2.0, "au sol {}, tour {}", t_sol.t, t_tour.t);
        // Le pilier qu'on retire se lit avec la tranche : la maison au sol devient une tour.
        let mut z = au_sol;
        for x in 0..DIMS[0] {
            z.relire_tranche(x, &Monde(pose(false)));
        }
        z.equilibre(&c, 300);
        assert!((z.air_a(TETE).unwrap().t + 10.0).abs() < 0.1);
    }

    #[test]
    fn le_soleil_d_hiver_chauffe_moins_selon_sa_hauteur() {
        // D2 : midi par ciel clair, au cœur de l'été puis de l'hiver : la force suit la hauteur réelle
        // du soleil (67°, puis 21°).
        use crate::domaine::climat::Environnement;
        use crate::domaine::jour::{CielDuJour, ReglageJour};
        use crate::domaine::meteo::MeteoJour;
        use crate::domaine::saisons::date;
        let r = Reglages::default();
        let meteo = MeteoJour::default();
        let reglage = ReglageJour::de(&r);
        let mut env = Environnement::exemple();
        env.heure = 12.0;
        env.ciel = CielDuJour::du_jour(42, &reglage);
        let (ete, _) = conditions_du_lieu(&env, &date(42, 0.5, 28), &meteo, &r, 10.0);
        env.ciel = CielDuJour::du_jour(98, &reglage);
        let (hiver, _) = conditions_du_lieu(&env, &date(98, 0.5, 28), &meteo, &r, 10.0);
        assert!((ete.soleil - 397.0).abs() < 5.0, "été {}", ete.soleil);
        assert!((hiver.soleil - 151.0).abs() < 5.0, "hiver {}", hiver.soleil);
        // Continu : d'un jour au suivant, jamais plus de quelques W/m².
        for jour in 0..112 {
            env.ciel = CielDuJour::du_jour(jour, &reglage);
            let (a, _) = conditions_du_lieu(&env, &date(jour, 0.5, 28), &meteo, &r, 10.0);
            env.ciel = CielDuJour::du_jour(jour + 1, &reglage);
            let (b, _) = conditions_du_lieu(&env, &date(jour + 1, 0.5, 28), &meteo, &r, 10.0);
            assert!((a.soleil - b.soleil).abs() < 15.0, "jour {jour} : {} puis {}", a.soleil, b.soleil);
        }
    }

    #[test]
    fn un_toit_de_verre_sur_la_derniere_couche_laisse_passer_le_soleil() {
        // O8 b : le toit de verre de la maison (y = 3) est la couche du haut de la zone.
        let origine = [-7, -9, -7];
        let soleil = Conditions {
            soleil: 400.0,
            ..Conditions::calmes(10.0, 10.0)
        };
        let ombre = Conditions::calmes(10.0, 10.0);
        let monde = Monde(maison("stone", None, "glass"));
        let au_soleil = Zone::lire(origine, DIMS, &monde, &soleil);
        let a_l_ombre = Zone::lire(origine, DIMS, &monde, &ombre);
        let (s, o) = (
            au_soleil.air_a(TETE).unwrap(),
            a_l_ombre.air_a(TETE).unwrap(),
        );
        assert!(s.piece && s.vitrage, "{s:?}");
        assert!(s.t > o.t + 3.0, "soleil {}, ombre {}", s.t, o.t);
        // Un toit opaque sur la dernière couche arrête toujours le soleil.
        let pierre = Zone::lire(origine, DIMS, &Monde(maison("stone", None, "stone")), &soleil);
        assert!(!pierre.air_a(TETE).unwrap().vitrage);
    }

    #[test]
    fn une_nuit_en_quelques_pas_suit_la_nuit_seconde_par_seconde() {
        // O8 d : maison de laine chauffée le soir, feu éteint pour la nuit, dix minutes de jeu de
        // nuit froide.
        let soir = Conditions::calmes(5.0, 10.0);
        let nuit = Conditions {
            vent_kmh: 10.0,
            ..Conditions::calmes(-8.0, 10.0)
        };
        let lecteur_feu = Monde(avec_feu(maison("stone", Some("white_wool"), "stone")));
        let eteint = Monde(maison("stone", Some("white_wool"), "stone"));
        let preparer = || {
            let mut z = Zone::lire(ORIGINE, DIMS, &lecteur_feu, &soir);
            for x in 0..DIMS[0] {
                z.relire_tranche(x, &eteint);
            }
            z
        };
        let mut lent = preparer();
        let mut rapide = preparer();
        let depart = lent.air_a(TETE).unwrap().t;
        for _ in 0..600 {
            lent.pas(&nuit, 1.0, Some(TETE));
        }
        rapide.avancer_longtemps(&nuit, 600.0, Some(TETE));
        let (tl, tr) = (lent.air_a(TETE).unwrap().t, rapide.air_a(TETE).unwrap().t);
        assert!(tl < depart - 1.0, "la nuit refroidit : {depart} puis {tl}");
        assert!((tl - tr).abs() < 1.0, "seconde par seconde {tl}, en dix pas {tr}");
        // Les murs aussi, pas seulement l'air.
        let mur = [3, 1, 0];
        let (ml, mr) = (
            lent.temperature(mur).unwrap(),
            rapide.temperature(mur).unwrap(),
        );
        assert!((ml - mr).abs() < 1.0, "mur {ml} et {mr}");
        // Une durée absurde ne fait rien.
        rapide.avancer_longtemps(&nuit, f32::NAN, None);
        rapide.avancer_longtemps(&nuit, -5.0, None);
        assert_eq!(rapide.air_a(TETE).unwrap().t, tr);
    }

    #[test]
    fn les_blocs_qui_rayonnent_ont_la_table_du_jeu() {
        // O3 : la même table que l'ancienne lecture du jeu, plus les bougies.
        assert_eq!(b("campfire").rayonnement, Some((10.0, 6.0)));
        assert_eq!(bloc_du_nom("campfire", false, false, 0).rayonnement, None);
        assert_eq!(b("soul_campfire").rayonnement, Some((-6.0, 5.0)));
        assert_eq!(bloc_du_nom("fire", true, false, 0).rayonnement, Some((8.0, 4.0)));
        assert_eq!(bloc_du_nom("soul_fire", true, false, 0).rayonnement, Some((-3.0, 3.0)));
        assert_eq!(bloc_du_nom("wall_torch", true, false, 0).rayonnement, Some((1.0, 2.0)));
        assert_eq!(b("lantern").rayonnement, Some((1.5, 3.0)));
        assert_eq!(b("blast_furnace").rayonnement, Some((5.0, 4.0)));
        assert_eq!(bloc_du_nom("furnace", false, false, 0).rayonnement, None);
        assert_eq!(b("lava").rayonnement, Some((50.0, 6.0)));
        assert_eq!(b("magma_block").rayonnement, Some((3.0, 2.0)));
        assert_eq!(b("ice").rayonnement, Some((-4.0, 4.0)));
        assert_eq!(b("packed_ice").rayonnement, Some((-6.0, 4.0)));
        assert_eq!(b("blue_ice").rayonnement, Some((-8.0, 4.0)));
        let bougies = bloc_du_nom("red_candle", false, true, 4).rayonnement.unwrap();
        assert!((bougies.0 - 1.2).abs() < 1e-6 && bougies.1 == 1.5);
        assert_eq!(bloc_du_nom("candle", false, false, 4).rayonnement, None);
        assert_eq!(b("stone").rayonnement, None);
    }

    #[test]
    fn les_sources_se_voient_dans_la_zone() {
        // O3 : un feu de camp à deux blocs de la tête, derrière une vitre, un mur de pierre ou rien.
        let avec = |entre: &'static str| {
            move |p: [i32; 3]| {
                if p == [2, 1, 0] {
                    b("campfire")
                } else if p == [1, 1, 0] {
                    if entre == "air" { Bloc::AIR } else { b(entre) }
                } else if p == [-2, 1, 0] {
                    b("packed_ice")
                } else if p[1] < 0 {
                    b("dirt")
                } else {
                    Bloc::AIR
                }
            }
        };
        let c = Conditions::calmes(10.0, 10.0);
        let vues = |entre: &'static str, t_amb: f32| {
            zone(avec(entre), &c).sources_vues(TETE, t_amb).unwrap()
        };
        let (libre, feu) = vues("air", 10.0);
        let feu_de_camp = libre.iter().find(|s| s.effet == 10.0).unwrap();
        assert_eq!(feu_de_camp.distance, 2.0);
        assert_eq!(feu_de_camp.blocs_interposes, 0);
        assert!(feu, "un feu à deux blocs sèche");
        // La glace rayonne du froid dans un air doux, pas dans le gel.
        assert!(libre.iter().any(|s| s.effet == -6.0));
        let (gel, _) = vues("air", -5.0);
        assert!(gel.iter().all(|s| s.effet != -6.0));
        // Le verre laisse passer le rayonnement ; la pierre l'arrête, et le feu ne sèche plus.
        let (vitre, feu_vitre) = vues("glass", 10.0);
        assert_eq!(
            vitre.iter().find(|s| s.effet == 10.0).unwrap().blocs_interposes,
            0
        );
        assert!(feu_vitre);
        let (mur, feu_mur) = vues("stone", 10.0);
        assert_eq!(mur.iter().find(|s| s.effet == 10.0).unwrap().blocs_interposes, 1);
        assert!(!feu_mur);
        let (teinte, _) = vues("tinted_glass", 10.0);
        assert_eq!(teinte.iter().find(|s| s.effet == 10.0).unwrap().blocs_interposes, 1);
        // Même somme que les sources lues dans le monde.
        assert!(climat::chaleur_sources(&libre) > 0.0);
        // La boîte de recherche sort de la zone : le jeu lit alors le monde.
        let z = zone(avec("air"), &c);
        assert!(z.sources_vues([5, 1, 0], 10.0).is_none());
        assert!(z.sources_vues([0, 8, 0], 10.0).is_none());
        assert!(z.sources_vues([i32::MAX, 0, 0], 10.0).is_none());
    }

    #[test]
    fn au_plus_vingt_quatre_rayons_vers_les_plus_proches() {
        // Un lac de lave sous les pieds : au plus 24 sources gardées, les plus proches d'abord.
        let lac = |p: [i32; 3]| {
            if p[1] == -1 {
                b("lava")
            } else if p[1] < -1 {
                b("stone")
            } else {
                Bloc::AIR
            }
        };
        let z = zone(lac, &Conditions::calmes(20.0, 15.0));
        let (vues, _) = z.sources_vues(TETE, 20.0).unwrap();
        assert_eq!(vues.len(), RAYONS_MAX);
        assert!(vues.windows(2).all(|w| w[0].distance <= w[1].distance));
        assert!(vues.iter().all(|s| s.distance < s.portee));
    }

    #[test]
    fn les_blocs_ont_leur_famille_et_leur_couleur() {
        assert_eq!(b("white_wool").famille, Some(Famille::Laine));
        assert!(b("white_wool").absorption < b("black_wool").absorption);
        assert_eq!(b("water").famille, Some(Famille::Eau));
        assert_eq!(b("oak_stairs").famille, Some(Famille::Bois));
        assert_eq!(b("deepslate_bricks").famille, Some(Famille::Brique));
        assert_eq!(b("cobblestone").famille, Some(Famille::Pierre));
        assert_eq!(b("glass_pane").transparence, 0.8);
        assert_eq!(b("blue_ice").plafond, Some(-8.0));
        // Petits objets : l'air passe, la bougie garde sa chaleur.
        assert!(b("candle").est_air() && b("candle").puissance > 0.0);
        assert!(b("oak_fence").est_air());
        // Les barreaux aèrent comme une grille sans ouvrir la pièce (revue F8).
        assert!(!b("iron_bars").est_air() && b("iron_bars").souffle == Souffle::Grille);
        assert_eq!(b("red_bed").famille, Some(Famille::Laine));
        assert_eq!(b("tinted_glass").transparence, 0.0);
        let feuilles = bloc_du_nom("oak_leaves", true, false, 0);
        assert!(feuilles.est_air() && feuilles.transparence < 1.0);
        assert!(bloc_du_nom("oak_door", true, false, 0).est_air());
        assert_eq!(bloc_du_nom("candle", false, true, 3).puissance, 120.0);
        assert_eq!(bloc_du_nom("campfire", false, false, 0).puissance, 0.0);
    }

    #[test]
    fn une_maison_close_est_une_piece_et_un_toit_ouvert_non() {
        let c = Conditions::calmes(0.0, 10.0);
        let z = zone(maison("stone", None, "stone"), &c);
        let air = z.air_a(TETE).unwrap();
        assert!(air.piece);
        assert_eq!(air.volume, 75);
        let ouverte = zone(maison("stone", None, "air"), &c);
        assert!(!ouverte.air_a(TETE).unwrap().piece);
    }

    #[test]
    fn la_laine_garde_mieux_la_chaleur_du_feu_que_la_pierre() {
        let c = Conditions::calmes(0.0, 10.0);
        let pierre = zone(avec_feu(maison("stone", None, "stone")), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        let bois = zone(avec_feu(maison("oak_planks", None, "oak_planks")), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        let laine = zone(avec_feu(maison("white_wool", None, "white_wool")), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(
            pierre > 5.0 && pierre < bois && bois < laine,
            "pierre {pierre}, bois {bois}, laine {laine}"
        );
    }

    #[test]
    fn une_deuxieme_couche_isole_en_plus() {
        let c = Conditions::calmes(0.0, 10.0);
        let seule = zone(avec_feu(maison("stone", None, "stone")), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        let doublee = zone(avec_feu(maison("stone", Some("white_wool"), "stone")), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(
            doublee > seule + 1.0,
            "pierre seule {seule}, doublée de laine {doublee}"
        );
    }

    #[test]
    fn sans_feu_une_maison_suit_le_sol_et_le_dehors() {
        // Hiver : dehors -5 °C, sol à 11 °C. La maison sans feu reste entre les deux.
        let c = Conditions::calmes(-5.0, 11.0);
        let t = zone(maison("stone", None, "stone"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(t > -5.0 && t < 11.0, "maison sans feu : {t}");
    }

    #[test]
    fn une_maison_enterree_est_fraiche_l_ete_et_douce_l_hiver() {
        // Tout est terre sauf la pièce : elle est enterrée.
        let enterree = |p: [i32; 3]| {
            if (0..3).all(|a| p[a] >= [-2, 0, -2][a] && p[a] <= [2, 2, 2][a]) {
                Bloc::AIR
            } else {
                b("dirt")
            }
        };
        let ete = zone(enterree, &Conditions::calmes(25.0, 11.0))
            .air_a(TETE)
            .unwrap();
        let hiver = zone(enterree, &Conditions::calmes(-5.0, 11.0))
            .air_a(TETE)
            .unwrap();
        assert!(ete.piece && ete.t < 16.0, "été : {}", ete.t);
        assert!(hiver.t > 6.0, "hiver : {}", hiver.t);
        // Une maison de bois en surface, à côté, suit bien plus le dehors.
        let surface = zone(
            maison("oak_planks", None, "oak_planks"),
            &Conditions::calmes(25.0, 11.0),
        )
        .air_a(TETE)
        .unwrap()
        .t;
        assert!(
            surface > ete.t + 3.0,
            "surface {surface}, enterrée {}",
            ete.t
        );
    }

    #[test]
    fn la_pierre_amortit_une_chaleur_soudaine() {
        let c = Conditions::calmes(10.0, 10.0);
        let mut pierre = zone(maison("stone", None, "stone"), &c);
        let mut verre = zone(maison("glass", None, "glass"), &c);
        let chaud = Conditions::calmes(30.0, 10.0);
        // Cinq heures de jeu (250 s) de forte chaleur : les murs légers suivent le dehors bien plus vite.
        for _ in 0..250 {
            pierre.pas(&chaud, 1.0, None);
            verre.pas(&chaud, 1.0, None);
        }
        let (tp, tv) = (pierre.air_a(TETE).unwrap().t, verre.air_a(TETE).unwrap().t);
        assert!(tp < tv - 3.0, "pierre {tp}, verre {tv}");
        // Toujours entre le départ et le dehors : le pas ne dépasse jamais.
        assert!(tp >= 10.0 && tv <= 30.0);
    }

    #[test]
    fn une_verriere_chauffe_au_soleil() {
        let c = Conditions {
            soleil: 400.0,
            ..Conditions::calmes(10.0, 10.0)
        };
        let verriere = zone(maison("stone", None, "glass"), &c)
            .air_a(TETE)
            .unwrap();
        let toit = zone(maison("stone", None, "stone"), &c)
            .air_a(TETE)
            .unwrap();
        assert!(verriere.piece);
        assert!(
            verriere.t > toit.t + 3.0,
            "verrière {}, toit de pierre {}",
            verriere.t,
            toit.t
        );
    }

    #[test]
    fn un_toit_noir_chauffe_plus_qu_un_toit_blanc() {
        let c = Conditions {
            soleil: 400.0,
            ..Conditions::calmes(20.0, 12.0)
        };
        let noir = zone(maison("stone", None, "black_concrete"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        let blanc = zone(maison("stone", None, "white_concrete"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(noir > blanc + 0.5, "toit noir {noir}, toit blanc {blanc}");
    }

    #[test]
    fn une_chambre_profite_de_la_maison_chauffee() {
        // Grande pièce de pierre chauffée ; dans un coin, une chambre de planches où se tient le joueur.
        let monde = |p: [i32; 3]| {
            let grande = (0..3).all(|a| p[a] >= [-5, 0, -5][a] && p[a] <= [5, 3, 5][a]);
            let coque = (0..3).all(|a| p[a] >= [-6, -1, -6][a] && p[a] <= [6, 4, 6][a]);
            let chambre_air = (0..3).all(|a| p[a] >= [-1, 0, -1][a] && p[a] <= [1, 1, 1][a]);
            let chambre = (0..3).all(|a| p[a] >= [-2, 0, -2][a] && p[a] <= [2, 2, 2][a]);
            if p[1] < 0 {
                b("dirt")
            } else if chambre_air {
                Bloc::AIR
            } else if chambre {
                b("oak_planks")
            } else if p == [4, 0, 4] {
                b("campfire")
            } else if grande {
                Bloc::AIR
            } else if coque {
                b("stone")
            } else {
                Bloc::AIR
            }
        };
        let c = Conditions::calmes(0.0, 10.0);
        let z = zone(monde, &c);
        let chambre = z.air_a(TETE).unwrap();
        let maison = z.air_a([4, 1, -4]).unwrap();
        assert!(chambre.piece && maison.piece);
        assert_ne!(chambre.volume, maison.volume);
        assert!(
            chambre.t > 3.0,
            "chambre : {}, maison : {}",
            chambre.t,
            maison.t
        );
    }

    #[test]
    fn un_igloo_tient_au_dessus_de_zero_avec_une_bougie() {
        let igloo = |p: [i32; 3]| {
            let air = (0..3).all(|a| p[a] >= [-1, 0, -1][a] && p[a] <= [1, 1, 1][a]);
            let coque = (0..3).all(|a| p[a] >= [-2, -1, -2][a] && p[a] <= [2, 2, 2][a]);
            if p == [1, 0, 1] {
                bloc_du_nom("candle", false, true, 4)
            } else if air {
                Bloc::AIR
            } else if coque || p[1] < 0 {
                b("snow_block")
            } else {
                Bloc::AIR
            }
        };
        // Nuit de taïga : -12 °C, vent de 20 km/h, sol à -3 °C.
        let c = Conditions {
            vent_kmh: 20.0,
            ..Conditions::calmes(-12.0, -3.0)
        };
        let mut z = zone(igloo, &c);
        for _ in 0..60 {
            z.pas(&c, 1.0, Some(TETE));
        }
        let t = z.air_a(TETE).unwrap().t;
        assert!(t > 0.0, "igloo : {t}");
    }

    #[test]
    fn la_glace_fait_une_piece_froide() {
        let monde = |p: [i32; 3]| {
            if p == [2, 0, 2] || p == [-2, 0, -2] {
                b("packed_ice")
            } else {
                maison("stone", None, "stone")(p)
            }
        };
        let c = Conditions::calmes(25.0, 12.0);
        let t = zone(monde, &c).air_a(TETE).unwrap().t;
        let sans = zone(maison("stone", None, "stone"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(t < sans - 2.0, "pièce froide {t}, sans glace {sans}");
    }

    /// Jours de jeu pour que la glace en `pos` absorbe toute sa réserve, dans ce monde.
    fn jours_de_fonte(monde: impl Fn([i32; 3]) -> Bloc, c: &Conditions, pos: [i32; 3]) -> f32 {
        let mut z = zone(monde, c);
        let mut total = 0.0;
        let mut reserve = f32::INFINITY;
        // Une heure de jeu (50 s) par pas, sur quarante jours au plus.
        for h in 1..=24 * 40 {
            z.pas(c, 50.0, Some(TETE));
            for (p, j, r) in z.prendre_fonte() {
                if p == pos {
                    total += j;
                    reserve = r;
                }
            }
            if total >= reserve {
                return h as f32 / 24.0;
            }
        }
        f32::INFINITY
    }

    fn avec_glace(nom: &'static str, monde: impl Fn([i32; 3]) -> Bloc) -> impl Fn([i32; 3]) -> Bloc {
        move |p| if p == [2, 0, 2] { b(nom) } else { monde(p) }
    }

    /// Durées de fonte, pour régler `RESERVE_GLACE` :
    /// `cargo test --lib durees_de_fonte -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn durees_de_fonte() {
        for (nom, c) in [
            ("printemps 15 °C", Conditions::calmes(15.0, 12.0)),
            ("été 25 °C", Conditions::calmes(25.0, 12.0)),
        ] {
            for glace in ["ice", "packed_ice", "blue_ice"] {
                let pierre = jours_de_fonte(avec_glace(glace, maison("stone", None, "stone")), &c, [2, 0, 2]);
                let feu = jours_de_fonte(
                    avec_glace(glace, avec_feu(maison("stone", None, "stone"))),
                    &c,
                    [2, 0, 2],
                );
                println!("{nom:>16} {glace:>11} : maison de pierre {pierre:.1} j, avec un feu {feu:.1} j");
            }
        }
    }

    #[test]
    fn la_glace_fond_dans_une_piece_chauffee() {
        let c = Conditions::calmes(15.0, 12.0);
        let monde = avec_glace("ice", avec_feu(maison("stone", None, "stone")));
        let j = jours_de_fonte(monde, &c, [2, 0, 2]);
        assert!(j < 10.0, "la glace tient {j} jours près d'un feu");
    }

    #[test]
    fn la_glace_ne_fond_pas_l_hiver() {
        let c = Conditions::calmes(-10.0, 2.0);
        let mut z = zone(avec_glace("ice", maison("stone", None, "stone")), &c);
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
        }
        let fonte: f32 = z.prendre_fonte().iter().map(|e| e.1).sum();
        assert_eq!(fonte, 0.0);
    }

    /// Une mare de 3 × 3 blocs sur deux de profondeur, dehors.
    fn mare(p: [i32; 3]) -> Bloc {
        if p[1] >= 0 {
            Bloc::AIR
        } else if p[1] >= -2 && (-1..=1).contains(&p[0]) && (-1..=1).contains(&p[2]) {
            b("water")
        } else {
            b("dirt")
        }
    }

    /// La même mare, d'eau de mer.
    fn mare_salee(p: [i32; 3]) -> Bloc {
        let bloc = mare(p);
        if bloc.reserve.is_some() { b("sea_water") } else { bloc }
    }

    /// Jours de jeu pour que l'eau en `pos` perde le froid d'un bloc de glace.
    fn jours_de_gel(c: &Conditions, pos: [i32; 3]) -> f32 {
        jours_de_gel_dans(mare, c, pos)
    }

    fn jours_de_gel_dans(monde: impl Fn([i32; 3]) -> Bloc, c: &Conditions, pos: [i32; 3]) -> f32 {
        let mut z = zone(monde, c);
        let mut total = 0.0;
        for h in 1..=24 * 40 {
            z.pas(c, 50.0, None);
            for (p, j, r) in z.prendre_gel() {
                if p == pos {
                    total += j;
                    if total >= r {
                        return h as f32 / 24.0;
                    }
                }
            }
        }
        f32::INFINITY
    }

    /// Durées de gel d'une mare, pour régler les valeurs :
    /// `cargo test --lib durees_de_gel -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn durees_de_gel() {
        for t in [-2.0, -5.0, -10.0, -20.0] {
            let calme = jours_de_gel(&Conditions::calmes(t, 2.0), [0, -1, 0]);
            let vent = jours_de_gel(
                &Conditions { vent_kmh: 20.0, ..Conditions::calmes(t, 2.0) },
                [0, -1, 0],
            );
            println!("{t:>5} °C : mare calme {calme:.1} j, vent 20 km/h {vent:.1} j");
        }
        for t in [-12.0, -15.0, -20.0, -30.0] {
            let calme = jours_de_gel_dans(mare_salee, &Conditions::calmes(t, 2.0), [0, -1, 0]);
            println!("{t:>5} °C : mer calme {calme:.1} j");
        }
    }

    /// Contre-revue passe 5, P3-M1 : le fond d'une mare, sous de l'eau, ne gèle pas ; sa surface oui.
    #[test]
    fn seule_la_surface_d_une_mare_gele() {
        let c = Conditions::calmes(-15.0, 2.0);
        let mut z = zone(mare, &c);
        let mut fond = 0.0;
        let mut surface = 0.0;
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
            for (p, j, _) in z.prendre_gel() {
                if p[1] == -2 {
                    fond += j;
                } else if p[1] == -1 {
                    surface += j;
                }
            }
        }
        assert_eq!(fond, 0.0);
        assert!(surface > 0.0);
    }

    #[test]
    fn une_mare_gele_l_hiver() {
        let j = jours_de_gel(&Conditions::calmes(-10.0, 2.0), [0, -1, 0]);
        assert!((1.0..=2.5).contains(&j), "la mare gèle en {j} jours");
    }

    #[test]
    fn l_eau_ne_gele_pas_au_dessus_de_zero() {
        let c = Conditions::calmes(5.0, 10.0);
        let mut z = zone(mare, &c);
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
        }
        assert!(z.prendre_gel().is_empty());
    }

    #[test]
    fn l_eau_ne_descend_pas_sous_zero() {
        let c = Conditions::calmes(-15.0, 2.0);
        let mut z = zone(mare, &c);
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
        }
        let t = z.temperature([0, -1, 0]).unwrap();
        assert!(t >= 0.0, "eau à {t} °C");
    }

    #[test]
    fn l_eau_de_mer_gele_a_moins_dix() {
        let b = b("sea_water");
        assert_eq!(b.plancher, Some(GEL_EAU_DE_MER));
        assert_eq!(b.reserve, Some(RESERVE_GEL));
        assert_eq!(b.famille, Some(Famille::Eau));
        assert_eq!(GEL_EAU_DE_MER, GEL_EAU_DOUCE - 10.0);
    }

    #[test]
    fn la_mer_ne_gele_pas_quand_la_mare_gele() {
        // A -5 °C, la mare gèle en quelques jours ; la mer, qui gèle à -10 °C, ne perd rien.
        let c = Conditions::calmes(-5.0, 2.0);
        let mut z = zone(mare_salee, &c);
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
        }
        assert!(z.prendre_gel().is_empty());
        assert!(jours_de_gel(&c, [0, -1, 0]).is_finite());
    }

    #[test]
    fn la_mer_gele_par_grand_froid() {
        // En miroir de la mare à -10 °C : la mer gèle à -20 °C dans le même temps, et ne gèle pas
        // d'une traite à -12 °C dans ce temps-là.
        let j = jours_de_gel_dans(mare_salee, &Conditions::calmes(-20.0, 2.0), [0, -1, 0]);
        let mare = jours_de_gel(&Conditions::calmes(-10.0, 2.0), [0, -1, 0]);
        assert!((1.0..=2.5).contains(&j), "la mer gèle en {j} jours");
        assert!((j - mare).abs() <= 0.25, "mer à -20 °C {j} j, mare à -10 °C {mare} j");
        let doux = jours_de_gel_dans(mare_salee, &Conditions::calmes(-12.0, 2.0), [0, -1, 0]);
        assert!(doux > 2.5 * j, "à -12 °C la mer gèle en {doux} jours");
    }

    #[test]
    fn l_eau_de_mer_ne_descend_pas_sous_moins_dix() {
        let c = Conditions::calmes(-25.0, 2.0);
        let mut z = zone(mare_salee, &c);
        for _ in 0..48 {
            z.pas(&c, 50.0, None);
        }
        let t = z.temperature([0, -1, 0]).unwrap();
        assert!(t >= GEL_EAU_DE_MER, "eau de mer à {t} °C");
        assert!(t < GEL_EAU_DOUCE - 5.0, "eau de mer à {t} °C : elle suit le froid sous 0 °C");
    }

    #[test]
    fn un_tas_de_glace_a_son_plafond_ne_fond_pas() {
        // Un cube de glace dans un air à 0 °C : rien ne vient le réchauffer.
        let c = Conditions::calmes(0.0, 0.0);
        let monde = |p: [i32; 3]| {
            if (0..3).all(|a| (-1..=1).contains(&p[a])) {
                b("ice")
            } else if p[1] < -1 {
                b("dirt")
            } else {
                Bloc::AIR
            }
        };
        let mut z = zone(monde, &c);
        for _ in 0..24 * 40 {
            z.pas(&c, 50.0, None);
        }
        let fonte: f32 = z.prendre_fonte().iter().map(|e| e.1).sum();
        assert_eq!(fonte, 0.0);
    }

    /// Fonte totale (J) et températures de la zone après `heures` heures de jeu.
    fn fonte_apres(monde: impl Fn([i32; 3]) -> Bloc, c: &Conditions, heures: u32) -> (f32, Zone) {
        let mut z = zone(monde, c);
        let mut total = 0.0;
        for _ in 0..heures {
            z.pas(c, 50.0, None);
            total += z.prendre_fonte().iter().map(|e| e.1).sum::<f32>();
        }
        (total, z)
    }

    /// Revue « frigo », B1 : deux glaces à leur plafond l'une contre l'autre gardaient une face de
    /// résistance nulle ; la zone devenait non finie et la glace ne fondait plus.
    #[test]
    fn deux_glaces_voisines_fondent_dans_une_piece_chaude() {
        let c = Conditions::calmes(20.0, 12.0);
        let une = |p: [i32; 3]| {
            if p == [2, 0, 2] {
                b("ice")
            } else {
                maison("stone", None, "stone")(p)
            }
        };
        let deux = |p: [i32; 3]| if p == [1, 0, 2] { b("ice") } else { une(p) };
        let (seule, _) = fonte_apres(une, &c, 24);
        let (paire, z) = fonte_apres(deux, &c, 24);
        assert!(seule > 0.0, "une glace : {seule} J");
        assert!(paire > seule, "une glace {seule} J, deux glaces {paire} J");
        assert!(z.t.iter().all(|t| t.is_finite()));
        assert!(z.pieces.iter().all(|p| p.t.is_finite()));
    }

    #[test]
    fn un_cube_de_glace_fond_dans_un_air_doux() {
        let c = Conditions::calmes(15.0, 12.0);
        for glace in ["ice", "packed_ice", "blue_ice"] {
            let monde = |p: [i32; 3]| {
                if (0..3).all(|a| (-1..=1).contains(&p[a])) {
                    b(glace)
                } else if p[1] < -1 {
                    b("dirt")
                } else {
                    Bloc::AIR
                }
            };
            let (total, z) = fonte_apres(monde, &c, 48);
            assert!(total > 0.0, "{glace} : {total} J");
            assert!(z.t.iter().all(|t| t.is_finite()), "{glace}");
            // Le cœur du cube, entouré de glace, reste à son plafond et fini.
            let coeur = z.temperature([0, 0, 0]).unwrap();
            assert!(
                coeur.is_finite() && coeur <= b(glace).plafond.unwrap() + 1e-3,
                "{glace} : cœur {coeur}"
            );
        }
    }

    #[test]
    fn la_glace_bleue_ne_fond_pas_sous_zero() {
        let c = Conditions::calmes(-5.0, -2.0);
        for glace in ["packed_ice", "blue_ice"] {
            let mut z = zone(avec_glace(glace, maison("stone", None, "stone")), &c);
            for _ in 0..48 {
                z.pas(&c, 50.0, None);
            }
            let fonte: f32 = z.prendre_fonte().iter().map(|e| e.1).sum();
            assert_eq!(fonte, 0.0, "{glace}");
        }
    }

    #[test]
    fn la_glace_bleue_dure_plus_que_la_glace() {
        let c = Conditions::calmes(20.0, 12.0);
        let glace = jours_de_fonte(avec_glace("ice", maison("stone", None, "stone")), &c, [2, 0, 2]);
        let bleue =
            jours_de_fonte(avec_glace("blue_ice", maison("stone", None, "stone")), &c, [2, 0, 2]);
        assert!(bleue > glace, "glace {glace} j, glace bleue {bleue} j");
    }

    #[test]
    fn la_glace_ne_chauffe_pas_l_hiver() {
        let c = Conditions {
            vent_kmh: 20.0,
            ..Conditions::calmes(-20.0, -5.0)
        };
        let sol_de_glace = |p: [i32; 3]| {
            if p[1] == -1 && p[0].abs() <= 2 && p[2].abs() <= 2 {
                b("packed_ice")
            } else {
                maison("oak_planks", None, "oak_planks")(p)
            }
        };
        let glace = zone(sol_de_glace, &c).air_a(TETE).unwrap().t;
        let terre = zone(maison("oak_planks", None, "oak_planks"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(
            glace <= terre + 0.5,
            "sol de glace {glace}, sol de terre {terre}"
        );
        // Un igloo de glace sans source suit le froid, sous le plafond de la glace.
        let igloo = zone(maison("packed_ice", None, "packed_ice"), &c)
            .air_a(TETE)
            .unwrap()
            .t;
        assert!(igloo < -5.0, "igloo de glace sans source : {igloo}");
    }

    #[test]
    fn une_porte_ouverte_un_instant_ne_vide_pas_la_piece() {
        use std::cell::Cell;
        let ouverte = Cell::new(false);
        let monde = |p: [i32; 3]| {
            if ouverte.get() && p[0] == 3 && p[2] == 0 && (0..=1).contains(&p[1]) {
                Bloc::AIR
            } else {
                avec_feu(maison("white_wool", None, "white_wool"))(p)
            }
        };
        let c = Conditions::calmes(-10.0, 5.0);
        let lecteur = Monde(monde);
        let mut z = Zone::lire(ORIGINE, DIMS, &lecteur, &c);
        let avant = z.air_a(TETE).unwrap().t;
        let x_porte = (3 - ORIGINE[0]) as usize;
        ouverte.set(true);
        z.relire_tranche(x_porte, &lecteur);
        z.pas(&c, 1.0, Some(TETE));
        assert!(
            !z.air_a(TETE).unwrap().piece,
            "porte ouverte : on n'est plus dans une pièce close"
        );
        ouverte.set(false);
        z.relire_tranche(x_porte, &lecteur);
        let apres = z.air_a(TETE).unwrap();
        assert!(apres.piece);
        assert!(
            apres.t > avant - 5.0,
            "avant {avant}, porte refermée {}",
            apres.t
        );
    }

    #[test]
    fn une_salle_coupee_par_le_bord_reste_une_piece() {
        // Salle de pierre de 18 blocs de long, plus longue que la zone (15), avec un feu.
        let salle = |p: [i32; 3]| {
            if p[1] < 0 {
                return b("dirt");
            }
            let dedans = (-1..=16).contains(&p[0]) && (0..=2).contains(&p[1]) && p[2].abs() <= 2;
            let coque = (-2..=17).contains(&p[0]) && (0..=3).contains(&p[1]) && p[2].abs() <= 3;
            if p == [1, 0, 1] {
                b("campfire")
            } else if dedans {
                Bloc::AIR
            } else if coque {
                b("stone")
            } else {
                Bloc::AIR
            }
        };
        let c = Conditions::calmes(-5.0, 8.0);
        let air = zone(salle, &c).air_a(TETE).unwrap();
        assert!(air.piece && air.t > -5.0, "{air:?}");
    }

    #[test]
    fn le_dehors_et_le_sol_suivent_le_lieu() {
        use crate::domaine::climat::Environnement;
        use crate::domaine::meteo::MeteoJour;
        use crate::domaine::saisons::date;
        let r = Reglages::default();
        let meteo = MeteoJour::default();
        let mut env = Environnement::exemple();
        env.heure = 12.0;
        let (midi, moyennes) = conditions_du_lieu(&env, &date(14, 0.5, 28), &meteo, &r, 10.0);
        assert!(midi.soleil > 0.0 && midi.t_dehors.is_finite() && moyennes.t_dehors.is_finite());
        assert!(
            moyennes.t_dehors < midi.t_dehors,
            "la moyenne du jour {} sous le midi {}",
            moyennes.t_dehors,
            midi.t_dehors
        );
        env.heure = 0.0;
        let (nuit, _) = conditions_du_lieu(&env, &date(14, 0.0, 28), &meteo, &r, 10.0);
        assert_eq!(nuit.soleil, 0.0);
        env.sous_terre = true;
        env.profondeur = 1.0;
        env.y = -20.0;
        env.heure = 12.0;
        let (cave, _) = conditions_du_lieu(&env, &date(14, 0.5, 28), &meteo, &r, 10.0);
        assert_eq!(cave.soleil, 0.0);
        assert!((cave.t_sol - climat::temperature_sol(&env, &r)).abs() < 1e-4);
    }

    #[test]
    fn la_mousson_assombrit_la_moyenne_du_soleil_sans_toucher_le_matin() {
        // Lot « amplitudes », revue F4 et F7 : chaque heure de la moyenne du jour (D3) a sa pluie.
        // À 10 h, la mousson (pluie de 12 h à 22 h) n'est pas encore là : même soleil que la veille,
        // dernier jour sec ; mais la moyenne du jour, elle, voit les heures de pluie.
        use crate::domaine::climat::Environnement;
        use crate::domaine::meteo::MeteoJour;
        use crate::domaine::saisons::date;
        let r = Reglages::default();
        let meteo = MeteoJour::default();
        let mut env = Environnement::du_biome_regle("minecraft:jungle", 0.95, 0.9, &r);
        env.heure = 10.0;
        let (sec, moyennes_sec) = conditions_du_lieu(&env, &date(41, 0.17, 28), &meteo, &r, 10.0);
        let (mousson, moyennes_mousson) = conditions_du_lieu(&env, &date(42, 0.17, 28), &meteo, &r, 10.0);
        assert!(sec.soleil > 0.0);
        assert!((sec.soleil - mousson.soleil).abs() <= 0.02 * sec.soleil, "{} / {}", sec.soleil, mousson.soleil);
        assert!(
            moyennes_mousson.soleil < 0.9 * moyennes_sec.soleil,
            "{} / {}",
            moyennes_mousson.soleil,
            moyennes_sec.soleil
        );
    }

    #[test]
    fn rien_ne_sort_des_bornes_quels_que_soient_les_blocs() {
        // Blocs tirés au hasard (générateur fixe), sans source : chaque température reste entre la
        // plus froide et la plus chaude des limites.
        let familles = [
            "air",
            "white_wool",
            "stone",
            "iron_block",
            "glass",
            "water",
            "dirt",
            "oak_planks",
        ];
        let monde = |p: [i32; 3]| {
            let h = (p[0].wrapping_mul(73_856_093)
                ^ p[1].wrapping_mul(19_349_663)
                ^ p[2].wrapping_mul(83_492_791)) as u32;
            match familles[(h % familles.len() as u32) as usize] {
                "air" => Bloc::AIR,
                nom => b(nom),
            }
        };
        let c = Conditions {
            vent_kmh: 40.0,
            soleil: 0.0,
            ecart_ciel: 4.0,
            ..Conditions::calmes(-10.0, 15.0)
        };
        let mut z = zone(monde, &c);
        for _ in 0..100 {
            z.pas(&c, 5.0, None);
        }
        for i in 0..z.t.len() {
            let t = z.temperature(z.position(i)).unwrap();
            assert!(
                t.is_finite() && (-14.01..=15.01).contains(&t),
                "case {i} : {t}"
            );
        }
    }

    #[test]
    fn un_bloc_pose_ferme_la_piece() {
        let c = Conditions::calmes(0.0, 10.0);
        let mut z = zone(maison("stone", None, "air"), &c);
        assert!(!z.air_a(TETE).unwrap().piece);
        let fermee = Monde(maison("stone", None, "stone"));
        for x in 0..DIMS[0] {
            z.relire_tranche(x, &fermee);
        }
        assert!(z.air_a(TETE).unwrap().piece);
    }

    #[test]
    fn recentrer_garde_les_temperatures_communes() {
        let c = Conditions::calmes(0.0, 10.0);
        let monde = avec_feu(maison("white_wool", None, "white_wool"));
        let mut z = zone(&monde, &c);
        let avant = z.air_a(TETE).unwrap().t;
        let lecteur = Monde(&monde);
        z.recentrer([ORIGINE[0] + 2, ORIGINE[1], ORIGINE[2]], &lecteur, &c);
        let apres = z.air_a(TETE).unwrap().t;
        assert!((avant - apres).abs() < 1.0, "avant {avant}, après {apres}");
    }

    #[test]
    fn une_puissance_non_finie_ne_reste_pas_dans_la_zone() {
        let c = Conditions::calmes(5.0, 11.0);
        let mut z = zone(maison("stone", None, "stone"), &c);
        z.puissance_propre.iter_mut().for_each(|q| *q = f32::INFINITY);
        z.equilibre(&c, 5);
        assert!(z.t.iter().all(|t| t.is_finite()), "equilibre");
        assert!(z.pieces.iter().all(|p| p.t.is_finite()), "pièces");
        let marques = vec![true; z.blocs.len()];
        z.puissance_propre.iter_mut().for_each(|q| *q = f32::NAN);
        z.equilibre_local(&c, 5, &marques);
        assert!(z.t.iter().all(|t| t.is_finite()), "equilibre_local");
    }

    /// La maison bâtie après l'arrivée du joueur (commande, piston) : relire les tranches suffit à
    /// la voir close, comme le fait le jeu après `block_changed`.
    #[test]
    fn une_maison_batie_apres_l_arrivee_se_voit_close_apres_relecture() {
        let c = Conditions::calmes(0.0, 10.0);
        let batie = std::cell::Cell::new(false);
        let maison_feu = avec_feu(maison("stone_bricks", None, "stone_bricks"));
        let monde = |p: [i32; 3]| {
            if batie.get() {
                maison_feu(p)
            } else if p[1] < 0 {
                b("dirt")
            } else {
                Bloc::AIR
            }
        };
        let lecteur = Monde(monde);
        let mut z = Zone::lire_partiel(ORIGINE, DIMS, &lecteur, &c, 25);
        assert!(!z.air_a(TETE).unwrap().piece);
        batie.set(true);
        for x in 0..DIMS[0] {
            z.relire_tranche(x, &lecteur);
        }
        for _ in 0..30 {
            if !z.a_converge() {
                z.equilibre_partiel(&c, 10);
            }
            z.pas(&c, 1.0, Some(TETE));
        }
        let a = z.air_a(TETE).unwrap();
        assert!(a.piece, "la maison doit être close : {a:?}");
        assert!(a.t > 0.5, "le feu doit chauffer : {a:?}");
    }

    // ------------------------------------------------------------ qualité de l'air (lot C)

    /// Volume de la pièce de `maison` : 5 × 3 × 5 blocs d'air.
    const VOLUME_MAISON: f32 = 75.0;

    #[test]
    fn un_feu_de_camp_vide_l_air_d_une_piece_close_et_pas_celui_du_dehors() {
        let c = Conditions::calmes(5.0, 10.0);
        let mut z = zone(avec_feu(maison("stone", None, "stone")), &c);
        z.initialiser_air(100.0);
        z.pas_air(1.0);
        // Le feu de camp prend une case de la pièce.
        let attendu = 100.0 + qualite::CONSO_FEU_DE_CAMP * 100.0 / (VOLUME_MAISON - 1.0);
        let a = z.air_a(TETE).unwrap();
        assert!(a.piece && (a.qualite - attendu).abs() < 0.01, "{a:?}");
        assert_eq!(z.air_a([6, 8, 6]).unwrap().qualite, 100.0);
        // Sous 30 %, le feu de camp s'étouffe.
        assert!(z.feux_etouffes().is_empty());
        for _ in 0..20 {
            z.pas_air(1.0);
        }
        // Minute par minute, le feu étouffé ne brûle plus l'air : la pièce plafonne vers 30 %.
        let a = z.air_a(TETE).unwrap().qualite;
        assert!(a > 20.0 && a < qualite::SEUIL_FEUX, "{a}");
        assert_eq!(z.feux_etouffes(), vec![[1, 0, 1]]);
    }

    #[test]
    fn l_air_d_une_piece_survit_a_un_bloc_pose_et_un_trou_la_vide() {
        let c = Conditions::calmes(5.0, 10.0);
        let mut z = zone(avec_feu(maison("stone", None, "stone")), &c);
        z.initialiser_air(100.0);
        z.pas_air(2.0);
        let avant = z.air_a(TETE).unwrap().qualite;
        // Un bloc posé dans la pièce reclasse les volumes : l'air reste celui de la pièce.
        let avec_bloc = |p: [i32; 3]| {
            if p == [-2, 0, -2] { b("stone") } else { avec_feu(maison("stone", None, "stone"))(p) }
        };
        z.relire_tranche(5, &Monde(avec_bloc));
        assert!((z.air_a(TETE).unwrap().qualite - avant).abs() < 0.01);
        // Un trou dans le mur : la pièce est le dehors, son air celui du lieu.
        let ouverte = |p: [i32; 3]| {
            if p == [3, 1, 0] { Bloc::AIR } else { avec_bloc(p) }
        };
        z.relire_tranche(10, &Monde(ouverte));
        let a = z.air_a(TETE).unwrap();
        assert!(!a.piece && a.qualite == 100.0, "{a:?}");
    }

    #[test]
    fn une_grille_de_cuivre_aere_la_piece_sans_l_ouvrir() {
        let c = Conditions::calmes(5.0, 10.0);
        let grille = |p: [i32; 3]| {
            if p == [3, 1, 0] { b("copper_grate") } else { avec_feu(maison("stone", None, "stone"))(p) }
        };
        let mut sans = zone(avec_feu(maison("stone", None, "stone")), &c);
        let mut avec = zone(grille, &c);
        for z in [&mut sans, &mut avec] {
            z.initialiser_air(100.0);
            for _ in 0..240 {
                z.pas_air(0.5);
            }
        }
        let a = avec.air_a(TETE).unwrap();
        assert!(a.piece, "la grille ne doit pas ouvrir la pièce");
        assert!(sans.air_a(TETE).unwrap().qualite < qualite::SEUIL_FEUX);
        // Équilibre : -8,1 % par minute de feu contre 12 % de l'écart au dehors (grille et fuite),
        // vers 32 %.
        let equilibre = 100.0
            + qualite::CONSO_FEU_DE_CAMP * 100.0 / (VOLUME_MAISON - 1.0) / (qualite::PART_GRILLE + qualite::FUITE);
        assert!((a.qualite - equilibre).abs() < 0.5, "{a:?} contre {equilibre}");
        // La grille laisse fuir la chaleur comme une vitre.
        assert_eq!(b("oxidized_copper_grate").famille, Some(Famille::Verre));
    }

    /// Une pièce avec une cheminée contre le mur du fond (z = 2). Avec conduit, l'air au-dessus du
    /// foyer est muré du côté de la pièce et monte jusqu'au dehors par un trou du toit ; sans
    /// conduit, ce tuyau est plein de briques.
    fn avec_cheminee(conduit: bool) -> impl Fn([i32; 3]) -> Bloc {
        move |p: [i32; 3]| {
            if p == [0, 0, 2] {
                return b(crate::domaine::chauffage::CHEMINEE);
            }
            let tuyau = p[0] == 0 && p[2] == 2 && (1..=3).contains(&p[1]);
            if tuyau {
                return if conduit { Bloc::AIR } else { b("bricks") };
            }
            // Le manteau : les cases de la pièce autour du tuyau sont murées.
            let manteau = (1..=2).contains(&p[1])
                && ((p[2] == 2 && (p[0] == -1 || p[0] == 1)) || (p[2] == 1 && p[0] == 0));
            if manteau {
                return b("bricks");
            }
            maison("stone", None, "stone")(p)
        }
    }

    #[test]
    fn la_cheminee_chauffe_la_piece_et_ne_fume_que_sans_conduit() {
        let c = Conditions::calmes(0.0, 10.0);
        let mut avec = zone(avec_cheminee(true), &c);
        let mut sans = zone(avec_cheminee(false), &c);
        let froide = zone(maison("stone", None, "stone"), &c).air_a(TETE).unwrap();
        assert_eq!(avec.conduit([0, 0, 2]), Some(true));
        assert_eq!(sans.conduit([0, 0, 2]), Some(false));
        let a = avec.air_a(TETE).unwrap();
        assert!(a.piece, "{a:?}");
        // Toute sa chaleur va à la pièce, rien au conduit.
        assert!((a.puissance - PUISSANCE_CHEMINEE).abs() < 1.0, "{a:?}");
        assert!(a.t > froide.t + 8.0, "{a:?} contre {froide:?}");
        for z in [&mut avec, &mut sans] {
            z.initialiser_air(100.0);
            z.pas_air(1.0);
        }
        assert_eq!(avec.air_a(TETE).unwrap().qualite, 100.0);
        assert!(sans.air_a(TETE).unwrap().qualite < 95.0);
        assert_eq!(avec.foyers_allumes(), vec![[0, 0, 2]]);
    }

    #[test]
    fn le_poele_chauffe_sans_fumer() {
        let c = Conditions::calmes(0.0, 10.0);
        let poele = |p: [i32; 3]| if p == [1, 0, 1] { b(crate::domaine::chauffage::POELE) } else { maison("stone", None, "stone")(p) };
        let mut z = zone(poele, &c);
        let froide = zone(maison("stone", None, "stone"), &c).air_a(TETE).unwrap();
        let a = z.air_a(TETE).unwrap();
        assert!(a.t > froide.t + 6.0, "{a:?}");
        z.initialiser_air(100.0);
        z.pas_air(5.0);
        assert_eq!(z.air_a(TETE).unwrap().qualite, 100.0);
    }

    #[test]
    fn les_plantes_eclairees_et_les_occupants_comptent() {
        let c = Conditions::calmes(10.0, 10.0);
        let mousse = |p: [i32; 3]| if p == [-2, 0, -2] { b("moss_block") } else { maison("stone", None, "stone")(p) };
        let mut z = zone(mousse, &c);
        z.initialiser_air(50.0);
        assert_eq!(z.plantes_des_pieces(), vec![[-2, 0, -2]]);
        assert_eq!(z.plantes_autour(TETE, 4), 1);
        // Pas éclairée : rien ne change.
        z.pas_air(1.0);
        assert_eq!(z.air_a(TETE).unwrap().qualite, 50.0);
        z.noter_plantes(&[[-2, 0, -2]]);
        z.pas_air(1.0);
        let volume = VOLUME_MAISON - 1.0;
        let attendu = 50.0 + 0.5 * 100.0 / volume;
        assert!((z.air_a(TETE).unwrap().qualite - attendu).abs() < 0.01);
        // Deux occupants : -0,6 % pour 100 blocs ; plante et occupants restent notés après un
        // reclassement (un bloc posé dehors).
        z.noter_occupants(&[TETE, [1, 1, 1], [40, 40, 40]]);
        let avant = z.air_a(TETE).unwrap().qualite;
        z.relire_tranche(0, &Monde(|p| if p == [-7, 6, -7] { b("stone") } else { mousse(p) }));
        z.pas_air(1.0);
        let attendu = avant + (0.5 - 0.6) * 100.0 / volume + qualite::FUITE * (50.0 - avant);
        assert!((z.air_a(TETE).unwrap().qualite - attendu).abs() < 0.01);
    }

    /// Revue F1 : une galerie de mine coupée par le bord de la zone n'est pas une pièce close ; ses
    /// torches ne la vident pas et ne s'éteignent pas, elle garde l'air du lieu.
    #[test]
    fn une_galerie_ouverte_avec_des_torches_garde_l_air_du_lieu() {
        let c = Conditions::calmes(10.0, 10.0);
        let galerie = |p: [i32; 3]| {
            if p[2] == 0 && (0..=1).contains(&p[1]) && p[0] <= 0 {
                if p == [-3, 1, 0] { bloc_du_nom("wall_torch", true, true, 0) } else { Bloc::AIR }
            } else {
                b("stone")
            }
        };
        let mut z = zone(galerie, &c);
        z.initialiser_air(70.0);
        let a = z.air_a(TETE).unwrap();
        assert!(!a.close, "{a:?}");
        for _ in 0..60 {
            z.pas_air(1.0);
        }
        assert_eq!(z.air_a(TETE).unwrap().qualite, 70.0);
        assert!(z.feux_etouffes().is_empty());
        // Même dans l'End (air du lieu à 0), un feu à l'air libre ne s'étouffe pas (F16, S11).
        let mut dehors = zone(avec_feu(|p: [i32; 3]| if p[1] < 0 { b("dirt") } else { Bloc::AIR }), &c);
        dehors.initialiser_air(0.0);
        assert!(dehors.feux_etouffes().is_empty());
    }

    /// Revue F8 : un trou à fumée dans le toit laisse la pièce close ; elle chauffe moins qu'une
    /// pièce fermée et s'aère comme par une grille.
    #[test]
    fn un_trou_a_fumee_chauffe_moins_sans_tout_perdre() {
        let c = Conditions::calmes(0.0, 10.0);
        let close = zone(avec_feu(maison("stone", None, "stone")), &c).air_a(TETE).unwrap();
        let froide = zone(maison("stone", None, "stone"), &c).air_a(TETE).unwrap();
        let troue = |p: [i32; 3]| if p == [0, 3, 0] { Bloc::AIR } else { avec_feu(maison("stone", None, "stone"))(p) };
        let mut z = zone(troue, &c);
        let a = z.air_a(TETE).unwrap();
        assert!(a.piece && a.close, "{a:?}");
        assert!(a.t < close.t - 0.5 && a.t > froide.t + 1.0, "{a:?} entre {froide:?} et {close:?}");
        z.initialiser_air(100.0);
        z.fixer_air_piece(z.piece_de[z.indice_de(TETE).unwrap()], 50.0);
        let feu = Bilan { feux: qualite::CONSO_FEU_DE_CAMP, grilles: 1, ..Bilan::default() };
        let attendu = qualite::air_apres(50.0, a.volume, &feu, 100.0, 1.0);
        z.pas_air(1.0);
        assert!((z.air_a(TETE).unwrap().qualite - attendu).abs() < 0.01);
    }

    /// Revue F5 et E13 : la nuit passe minute par minute ; un foyer dont le bois finit s'éteint et
    /// ne chauffe plus.
    #[test]
    fn la_nuit_eteint_le_foyer_quand_son_bois_finit() {
        let c = Conditions::calmes(0.0, 10.0);
        let poele = |p: [i32; 3]| if p == [1, 0, 1] { b(crate::domaine::chauffage::POELE) } else { maison("stone", None, "stone")(p) };
        let mut z = zone(poele, &c);
        z.initialiser_air(100.0);
        assert!(z.air_a(TETE).unwrap().puissance > 0.0);
        z.nuit(&c, 600.0, Some(TETE), true, &[([1, 0, 1], 120.0)]);
        assert_eq!(z.air_a(TETE).unwrap().puissance, 0.0);
        assert!(z.foyers_allumes().is_empty());
        // Une cheminée avec conduit dans une base de l'End à 0 % s'étouffe aussi.
        let mut end = zone(avec_cheminee(true), &c);
        end.initialiser_air(0.0);
        assert_eq!(end.feux_etouffes(), vec![[0, 0, 2]]);
    }

    /// Une grille posée sur la cheminée bouche le conduit : la cheminée fume.
    #[test]
    fn une_grille_sur_la_cheminee_bouche_le_conduit() {
        let c = Conditions::calmes(0.0, 10.0);
        let grille = |p: [i32; 3]| if p == [0, 1, 2] { b("copper_grate") } else { avec_cheminee(true)(p) };
        let z = zone(grille, &c);
        assert_eq!(z.conduit([0, 0, 2]), Some(false));
    }

    #[test]
    fn une_base_close_de_l_end_part_de_zero_et_une_bouteille_l_emplit() {
        let c = Conditions::calmes(-10.0, -10.0);
        let mut z = zone(maison("stone", None, "stone"), &c);
        z.initialiser_air(0.0);
        assert_eq!(z.air_a(TETE).unwrap().qualite, 0.0);
        let volume = z.ajouter_air(TETE, qualite::apport_bouteille(75, 1.0)).unwrap();
        assert_eq!(volume, 75);
        assert!((z.air_a(TETE).unwrap().qualite - 10.0 * 100.0 / VOLUME_MAISON).abs() < 0.01);
        // Dehors, la bouteille se perd.
        assert_eq!(z.ajouter_air([6, 8, 6], 10.0), None);
        z.fixer_air_dehors(f32::NAN);
        assert_eq!(z.air_a([6, 8, 6]).unwrap().qualite, 100.0);
    }

    // ------------------------------------------------------------ pièce froide (revue « frigo »)

    /// Zone et tête du joueur des essais de pièce froide : la zone du jeu (25 × 19 × 25), pieds en
    /// (0, 0, 0).
    const DIMS_JEU: [usize; 3] = [25, 19, 25];
    const ORIGINE_JEU: [i32; 3] = [-12, -6, -12];

    /// Printemps sous terre, comme les mesures de l'auteur : dehors vers 6 °C, cave à 12 °C.
    fn printemps_sous_terre() -> Conditions {
        Conditions::calmes(6.5, 12.0)
    }

    /// Une pièce froide enterrée : terre partout jusqu'à y = 4, air au-dessus ; l'intérieur de
    /// `min` à `max` (inclus) est de l'air, sauf ce que `dedans` y pose ; la coque (blocs à un bloc
    /// de l'intérieur) est donnée par `coque`, la terre sinon.
    fn piece_froide(
        min: [i32; 3],
        max: [i32; 3],
        dedans: impl Fn([i32; 3]) -> Option<&'static str>,
        coque: impl Fn([i32; 3]) -> Option<&'static str>,
    ) -> impl Fn([i32; 3]) -> Bloc {
        move |p: [i32; 3]| {
            let interieur = (0..3).all(|a| p[a] >= min[a] && p[a] <= max[a]);
            let distance = (0..3)
                .map(|a| (min[a] - p[a]).max(p[a] - max[a]).max(0))
                .max()
                .unwrap_or(0);
            if interieur {
                return dedans(p).map(b).unwrap_or(Bloc::AIR);
            }
            if distance == 1
                && let Some(nom) = coque(p)
            {
                return b(nom);
            }
            if p[1] <= 4 { b("dirt") } else { Bloc::AIR }
        }
    }

    /// Cas 3 des mesures : 27 blocs d'air, 15 glaces bleues posées au sol, un coffre double, sans torche.
    fn cas_3(glace: &'static str) -> impl Fn([i32; 3]) -> Bloc {
        // Intérieur 7 × 2 × 3 : deux rangées de glace au sol, la troisième au milieu, le coffre au centre.
        piece_froide(
            [-3, 0, -1],
            [3, 1, 1],
            move |p| match p {
                [0 | 1, 0, 0] => Some("chest"),
                [x, 0, z] if z != 0 => (x > -3 || z == -1).then_some(glace),
                [-3 | -2, 0, 0] => Some(glace),
                _ => None,
            },
            |p| (p == [-4, 0, 0] || p == [-4, 1, 0]).then_some("oak_door"),
        )
    }

    /// Cas 4 : un réduit de 2 × 2 × 2 blocs d'air, murs et plafond de glace, coffre double et
    /// porte dans les murs, sol de terre.
    fn cas_4(glace: &'static str) -> impl Fn([i32; 3]) -> Bloc {
        piece_froide(
            [0, 0, 0],
            [1, 1, 1],
            |_| None,
            move |p| match p {
                [0 | 1, 0, -1] => Some("chest"),
                [-1, 0 | 1, 0] => Some("oak_door"),
                [_, -1, _] => None,
                _ => Some(glace),
            },
        )
    }

    /// Salle de 5 × 2 × 4 blocs (40 cases) : `nombre` glaces au sol, rangée après rangée, le coffre
    /// double dans le mur du fond, et `torches` torches au mur à hauteur de tête. Avec dix glaces,
    /// 30 blocs d'air.
    fn salle(glace: &'static str, nombre: usize, torches: usize) -> impl Fn([i32; 3]) -> Bloc {
        let interieur = piece_froide(
            [-2, 0, -2],
            [2, 1, 1],
            move |p| match p {
                [x, 0, z @ (-2 | 1 | -1)] => {
                    let rangee = [0, 2, 0, 1][(z + 2) as usize];
                    ((x + 2) as usize + 5 * rangee < nombre).then_some(glace)
                }
                _ => None,
            },
            |p| match p {
                [0 | 1, 0, -3] => Some("chest"),
                [-3, 0 | 1, 0] => Some("oak_door"),
                _ => None,
            },
        );
        move |p| match p {
            [x @ -2..=2, 1, 1] if ((x + 2) as usize) < torches => {
                bloc_du_nom("torch", true, true, 0)
            }
            _ => interieur(p),
        }
    }

    /// Petit frigo : réduit de 2 × 2 × 2 blocs d'air, coffre double dans le mur, dix glaces : quatre
    /// sous le sol, quatre au mur du fond, deux sur un côté ; plafond et reste des murs en terre.
    fn petit_frigo(glace: &'static str) -> impl Fn([i32; 3]) -> Bloc {
        piece_froide(
            [0, 0, 0],
            [1, 1, 1],
            |_| None,
            move |p| match p {
                [0 | 1, 0, -1] => Some("chest"),
                [-1, 0 | 1, 0] => Some("oak_door"),
                [0 | 1, -1, 0 | 1] | [0 | 1, 0 | 1, 2] | [2, 0 | 1, 1] => Some(glace),
                _ => None,
            },
        )
    }

    /// Température de la pièce froide à l'arrivée du joueur, puis après `secondes` de jeu avec lui
    /// dedans, puis le plus haut atteint, puis une minute après son départ.
    fn frigo(
        monde: impl Fn([i32; 3]) -> Bloc,
        tete: [i32; 3],
        secondes: u32,
    ) -> (f32, f32, f32, f32) {
        let c = printemps_sous_terre();
        let mut z = Zone::lire(ORIGINE_JEU, DIMS_JEU, &Monde(monde), &c);
        while !z.a_converge() {
            z.equilibre(&c, 150);
        }
        let t0 = z.air_a(tete).unwrap().t;
        assert!(z.air_a(tete).unwrap().piece);
        let mut haut = t0;
        for _ in 0..secondes {
            z.pas(&c, 1.0, Some(tete));
            haut = haut.max(z.air_a(tete).unwrap().t);
        }
        let t1 = z.air_a(tete).unwrap().t;
        for _ in 0..60 {
            z.pas(&c, 1.0, None);
        }
        (t0, t1, haut, z.air_a(tete).unwrap().t)
    }

    #[test]
    #[ignore]
    fn tableau_des_frigos() {
        for glace in ["ice", "packed_ice", "blue_ice"] {
            let r = frigo(cas_3(glace), [0, 1, 0], 30);
            println!(
                "cas 3 {glace:>10} : {:.1} à l'arrivée, {:.1} après 30 s (haut {:.1}), {:.1} une minute après",
                r.0, r.1, r.2, r.3
            );
            let r = frigo(cas_4(glace), [0, 1, 0], 30);
            println!(
                "cas 4 {glace:>10} : {:.1} à l'arrivée, {:.1} après 30 s (haut {:.1}), {:.1} une minute après",
                r.0, r.1, r.2, r.3
            );
            let r = frigo(petit_frigo(glace), [0, 1, 0], 30);
            println!(
                "petit {glace:>10} : {:.1} à l'arrivée, {:.1} après 30 s (haut {:.1}), {:.1} une minute après",
                r.0, r.1, r.2, r.3
            );
            for n in [10, 15] {
                for torches in [0, 1, 3] {
                    let r = frigo(salle(glace, n, torches), [0, 1, 0], 30);
                    println!(
                        "salle {n} glaces {torches} torches {glace:>10} : {:.1} à l'arrivée, {:.1} après 30 s (haut {:.1}), {:.1} une minute après",
                        r.0, r.1, r.2, r.3
                    );
                }
            }
        }
        // Durée de la glace d'un frigo : la chaleur absorbée en un jour, rapportée à la réserve.
        for (nom, monde, n) in [
            (
                "salle, 10 glaces bleues",
                Box::new(salle("blue_ice", 10, 0)) as Box<dyn Fn([i32; 3]) -> Bloc>,
                10.0,
            ),
            (
                "petit frigo, glace bleue",
                Box::new(petit_frigo("blue_ice")),
                10.0,
            ),
            ("cas 3, glace bleue", Box::new(cas_3("blue_ice")), 15.0),
        ] {
            let c = printemps_sous_terre();
            let mut z = Zone::lire(ORIGINE_JEU, DIMS_JEU, &Monde(monde), &c);
            while !z.a_converge() {
                z.equilibre(&c, 150);
            }
            let mut total = 0.0;
            for _ in 0..24 {
                z.pas(&c, 50.0, None);
                total += z.prendre_fonte().iter().map(|e| e.1).sum::<f32>();
            }
            let reserve = b("blue_ice").reserve.unwrap() * n;
            if total > 0.0 {
                println!("{nom} : la glace dure {:.0} jours", reserve / total);
            } else {
                println!("{nom} : la glace ne fond pas, ce qui l'entoure est sous 0 °C");
            }
        }
        let r = frigo(salle("blue_ice", 0, 0), [0, 1, 0], 30);
        println!(
            "salle sans glace : {:.1} à l'arrivée, {:.1} après 30 s",
            r.0, r.1
        );
    }

    /// Cas 3 des mesures de l'auteur : 27 blocs d'air, une quinzaine de glaces bleues au sol, sans
    /// torche. Il mesurait 0 °C ; la pièce doit tenir nettement sous 0 °C, et le joueur ne la
    /// réchauffe guère.
    #[test]
    fn une_salle_de_glace_bleue_tient_nettement_sous_zero() {
        let (arrivee, apres, _, ensuite) = frigo(cas_3("blue_ice"), [0, 1, 0], 30);
        assert!(arrivee <= -5.0, "salle de glace bleue à {arrivee} °C");
        assert!(
            apres - arrivee <= 1.0,
            "{arrivee} °C, {apres} °C après 30 s avec le joueur"
        );
        assert!(
            ensuite - arrivee <= 0.2,
            "{arrivee} °C, {ensuite} °C une minute après"
        );
    }

    /// Cas 4 : le réduit de 8 blocs d'air entouré de glace bleue, où l'on entre par une porte
    /// depuis un couloir qui monte au jour. Il mesurait -4 °C en entrant et le voyait remonter
    /// vite ; ouvrir la porte et rester 30 s doit le laisser à 1 °C près de son froid.
    #[test]
    fn le_reduit_de_glace_bleue_tient_quand_on_y_entre() {
        use std::cell::Cell;
        let ouverte = Cell::new(false);
        let monde = |p: [i32; 3]| {
            let porte = p[0] == -1 && p[2] == 0 && (0..=1).contains(&p[1]);
            let couloir = (-6..=-2).contains(&p[0]) && p[2] == 0 && (0..=1).contains(&p[1]);
            let puits = p[0] == -6 && p[2] == 0 && (2..=4).contains(&p[1]);
            if porte && ouverte.get() || couloir || puits {
                Bloc::AIR
            } else {
                cas_4("blue_ice")(p)
            }
        };
        let c = printemps_sous_terre();
        let lecteur = Monde(monde);
        let mut z = Zone::lire(ORIGINE_JEU, DIMS_JEU, &lecteur, &c);
        while !z.a_converge() {
            z.equilibre(&c, 150);
        }
        let tete = [0, 1, 0];
        let froid = z.air_a(tete).unwrap().t;
        assert!(froid <= -7.0, "réduit à {froid} °C");
        // La porte reste ouverte deux secondes, le temps d'entrer.
        let x_porte = (-1 - ORIGINE_JEU[0]) as usize;
        ouverte.set(true);
        z.relire_tranche(x_porte, &lecteur);
        z.pas(&c, 1.0, Some([-2, 1, 0]));
        z.pas(&c, 1.0, Some(tete));
        ouverte.set(false);
        z.relire_tranche(x_porte, &lecteur);
        for _ in 0..30 {
            z.pas(&c, 1.0, Some(tete));
        }
        let dedans = z.air_a(tete).unwrap();
        assert!(dedans.piece);
        assert!(
            dedans.t <= froid + 1.0,
            "réduit à {froid} °C, {} °C après 30 s dedans",
            dedans.t
        );
        // Le joueur parti, il retrouve son froid.
        for _ in 0..60 {
            z.pas(&c, 1.0, None);
        }
        let t = z.air_a(tete).unwrap().t;
        assert!(
            t <= froid + 0.2,
            "réduit à {froid} °C, {t} °C une minute après"
        );
    }

    /// Une dizaine de glaces bleues autour d'un coffre suffisent à un frigo bien sous 0 °C ; la
    /// glace compactée et la glace ordinaire en font moins, dans cet ordre.
    #[test]
    fn dix_glaces_bleues_autour_d_un_coffre_font_un_frigo() {
        let (bleue, apres, _, _) = frigo(petit_frigo("blue_ice"), [0, 1, 0], 30);
        assert!(bleue <= -5.0, "petit frigo de glace bleue à {bleue} °C");
        assert!(
            apres - bleue <= 1.5,
            "{bleue} °C, {apres} °C après 30 s avec le joueur"
        );
        let compactee = frigo(petit_frigo("packed_ice"), [0, 1, 0], 0).0;
        let glace = frigo(petit_frigo("ice"), [0, 1, 0], 0).0;
        assert!(
            bleue < compactee - 2.0 && compactee < glace - 2.0,
            "{glace}, {compactee}, {bleue} °C"
        );
        assert!(
            compactee < 0.0,
            "petit frigo de glace compactée à {compactee} °C"
        );
    }

    /// Une salle de 30 blocs d'air et dix glaces bleues passe sous 0 °C sans torche ; une torche
    /// ne la ruine pas, trois la réchauffent davantage.
    #[test]
    fn une_salle_de_trente_blocs_et_dix_glaces_bleues_passe_sous_zero() {
        let sans = frigo(salle("blue_ice", 10, 0), [0, 1, 0], 0).0;
        let une = frigo(salle("blue_ice", 10, 1), [0, 1, 0], 0).0;
        let trois = frigo(salle("blue_ice", 10, 3), [0, 1, 0], 0).0;
        assert!(sans <= -4.5, "salle à {sans} °C");
        assert!(
            sans < une && une < trois,
            "sans torche {sans}, une {une}, trois {trois} °C"
        );
        assert!(une <= -4.0, "salle avec une torche à {une} °C");
        let compactee = frigo(salle("packed_ice", 10, 0), [0, 1, 0], 0).0;
        let glace = frigo(salle("ice", 10, 0), [0, 1, 0], 0).0;
        assert!(
            sans < compactee && compactee < glace,
            "{glace}, {compactee}, {sans} °C"
        );
        let rien = frigo(salle("ice", 0, 0), [0, 1, 0], 0).0;
        assert!(
            glace < rien - 5.0,
            "salle sans glace {rien}, avec glace {glace} °C"
        );
    }

    /// Revue « frigo » : un coffre entre deux pièces closes prend la plus froide ; dans un mur
    /// côté dehors, la pièce et pas le dehors ; au bord de la zone, la pièce qu'il touche ; un
    /// tonneau fermé fait comme un coffre, ouvert il est l'air de la pièce.
    #[test]
    fn un_rangement_prend_la_piece_close_la_plus_froide() {
        // Deux pièces de 3 × 2 × 3 séparées par un mur de pierre en x = 0 ; glace bleue dans celle
        // de l'est ; coffre dans le mur commun, un autre dans le mur ouest (côté dehors), un tonneau
        // posé dans la pièce est, ouvert ou fermé.
        fn monde(tonneau_ouvert: bool) -> impl Fn([i32; 3]) -> Bloc {
            move |p: [i32; 3]| {
                let [x, y, z] = p;
                let ouest = (-3..=-1).contains(&x) && (0..=1).contains(&y) && (-1..=1).contains(&z);
                let est = (1..=3).contains(&x) && (0..=1).contains(&y) && (-1..=1).contains(&z);
                let coque = (-4..=4).contains(&x) && (-1..=2).contains(&y) && (-2..=2).contains(&z);
                match p {
                    [0, 0, 0] | [-4, 0, 0] => b("chest"),
                    [2, 0, 1] => bloc_du_nom("barrel", tonneau_ouvert, false, 0),
                    [3, 0, 1] => b("blue_ice"),
                    _ if ouest || est => Bloc::AIR,
                    _ if coque || y < 0 => b("stone"),
                    _ => Bloc::AIR,
                }
            }
        }
        let c = Conditions::calmes(15.0, 12.0);
        let z = zone(monde(false), &c);
        let (t_ouest, t_est) = (
            z.air_a([-2, 1, 0]).unwrap().t,
            z.air_a([2, 1, 0]).unwrap().t,
        );
        assert!(t_est < t_ouest - 1.0, "ouest {t_ouest}, est {t_est}");
        assert_eq!(
            z.air_contre([0, 0, 0]),
            Some(t_est),
            "entre deux pièces, la plus froide"
        );
        assert_eq!(
            z.air_contre([-4, 0, 0]),
            Some(t_ouest),
            "le dehors ne compte pas"
        );
        assert_eq!(
            z.air_contre([2, 0, 1]),
            Some(t_est),
            "un tonneau fermé, comme un coffre"
        );
        let ouvert = zone(monde(true), &c);
        let air = ouvert.air_a([2, 0, 1]).unwrap();
        assert!(air.piece);
        assert_eq!(
            ouvert.air_contre([2, 0, 1]),
            Some(air.t),
            "un tonneau ouvert est l'air de la pièce"
        );
        // Un mur de terre au bord de la zone (x = 7) touchant une pièce coupée par le bord.
        let bord = |p: [i32; 3]| {
            let salle =
                (3..=7).contains(&p[0]) && (0..=1).contains(&p[1]) && (-1..=1).contains(&p[2]);
            if p == [7, 0, -2] {
                b("chest")
            } else if salle {
                Bloc::AIR
            } else if p[1] <= 3 {
                b("dirt")
            } else {
                Bloc::AIR
            }
        };
        let z = zone(bord, &c);
        let salle = z.air_a([5, 1, 0]).unwrap();
        assert!(salle.piece);
        assert_eq!(
            z.air_contre([7, 0, -2]),
            Some(salle.t),
            "au bord de la zone"
        );
        assert_eq!(
            z.air_contre([7, 0, -3]),
            None,
            "un bloc au bord qui ne touche rien"
        );
    }

    /// Un coffre est un bloc plein : ce qu'il garde prend l'air de la pièce contre lui.
    #[test]
    fn un_coffre_prend_l_air_de_la_piece_qu_il_touche() {
        let c = printemps_sous_terre();
        let mut z = Zone::lire(ORIGINE_JEU, DIMS_JEU, &Monde(cas_4("blue_ice")), &c);
        while !z.a_converge() {
            z.equilibre(&c, 150);
        }
        let piece = z.air_a([0, 1, 0]).unwrap().t;
        assert!(
            z.air_a([0, 0, -1]).is_none(),
            "le coffre n'est pas de l'air"
        );
        assert_eq!(z.air_contre([0, 0, -1]), Some(piece));
        assert_eq!(z.air_contre([0, 1, 0]), Some(piece));
        // Un bloc qui ne touche aucune pièce close ne dit rien.
        assert_eq!(z.air_contre([5, -3, 5]), None);
    }

    /// Contre-revue FR-M1 : une glace encastrée dans un mur entre air froid d'hiver et pièce chaude
    /// (ou pierre plus chaude que son plafond) doit converger sans oscillation 2-périodique infinie.
    #[test]
    fn glace_en_mur_d_hiver_converge_sans_osciller() {
        for (glace, t_dehors) in [("ice", -15.0f32), ("blue_ice", -18.0f32)] {
            let c = Conditions {
                t_dehors,
                vent_kmh: 20.0,
                soleil: 0.0,
                ecart_ciel: 0.0,
                t_sol: 6.0,
            };
            // Petite pièce de pierre chauffée par une torche/feu avec un bloc de glace dans le mur extérieur.
            let monde = |p: [i32; 3]| {
                let dedans = (-1..=1).contains(&p[0])
                    && (0..=1).contains(&p[1])
                    && (-1..=1).contains(&p[2]);
                let mur = (-2..=2).contains(&p[0])
                    && (-1..=2).contains(&p[1])
                    && (-2..=2).contains(&p[2]);
                if p == [0, 0, 0] {
                    bloc_du_nom("minecraft:campfire", false, true, 0)
                } else if dedans {
                    Bloc::AIR
                } else if p == [2, 1, 0] {
                    b(glace)
                } else if mur || p[1] < 0 {
                    b("stone")
                } else {
                    Bloc::AIR
                }
            };
            let mut z = Zone::lire([-4, -2, -4], [9, 6, 9], &Monde(monde), &c);
            let fini = z.equilibre_partiel(&c, 400);
            assert!(
                fini && z.a_converge(),
                "la zone avec {glace} en mur d'hiver n'a pas convergé (ecart={})",
                z.ecart_equilibre
            );
        }
    }

    /// Contre-revue FR-M2 : un tonneau encastré dans le mur extérieur d'un frigo reste plein
    /// (`passable = false` même ouvert) ; la pièce reste close et `air_contre` lit le frigo.
    #[test]
    fn un_tonneau_dans_le_mur_d_un_frigo_reste_plein() {
        let c = Conditions::calmes(20.0, 12.0);
        let monde = |p: [i32; 3]| {
            let dedans = (0..=1).contains(&p[0]) && (0..=1).contains(&p[1]) && (0..=1).contains(&p[2]);
            let mur = (-1..=2).contains(&p[0]) && (-1..=2).contains(&p[1]) && (-1..=2).contains(&p[2]);
            if p == [0, 0, 0] {
                b("blue_ice")
            } else if p == [-1, 1, 0] {
                bloc_du_nom("barrel", false, false, 0)
            } else if dedans {
                Bloc::AIR
            } else if mur || p[1] < 0 {
                b("stone")
            } else {
                Bloc::AIR
            }
        };
        let z = zone(monde, &c);
        let air = z.air_a([1, 1, 0]).unwrap();
        assert!(air.piece, "le frigo reste clos avec un tonneau dans son mur");
        assert!(air.t < 12.0, "le frigo reste nettement plus froid que les 20 °C dehors ({:.1} °C)", air.t);
        assert_eq!(z.air_contre([-1, 1, 0]), Some(air.t));
    }
}
