//! Élevage selon la température, la saison et les caves (§10 B).
//!
//! Une seule table d'espèces (`ESPECES`) sert au stress, à l'apparition naturelle et à l'état
//! qu'on lit sur la bête (lot E, 15/12/2026). Chaque espèce a deux plages :
//! - la plage de **confort** : hors d'elle, le stress monte (2 points par jour et par degré) et,
//!   au-delà de 60 puis 90, la bête souffre puis meurt en quelques jours ;
//! - la plage de **survie** : hors d'elle, la bête n'apparaît pas et meurt en quelques heures.
//!
//! Kolann, 15/12/2026 : « C'est bien que les animaux meurent dans un climat inadapté » ; « c'est
//! mieux si il n'apparaissent pas » ; « chaque animal doit avoir une plage de confort. Pas de
//! dromadaire dans un binôme froid l'hiver et pas de lapin suis 50° ».

use super::saisons::Saison;

/// Ce qu'une bête mange l'hiver, au râtelier ou à la main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fourrage {
    /// Herbivores : le foin du râtelier.
    Foin,
    /// Poules : le grain.
    Grain,
    /// Cochons et lapins : les légumes.
    Legumes,
    /// Faune sauvage, prédateurs, bêtes des caves : pas de faim d'hiver.
    Aucun,
}

/// Plages d'une espèce, en °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Espece {
    pub confort_bas: f32,
    pub confort_haut: f32,
    pub survie_bas: f32,
    pub survie_haut: f32,
    /// Créature des caves ou du Nether : ni ciel, ni saison, ni plage.
    pub cave: bool,
    pub fourrage: Fourrage,
}

/// (identifiants, confort bas, confort haut, survie bas, survie haut, fourrage). Valeurs inspirées
/// de la vraie bête ; la source de chacune est en commentaire. Les créatures aquatiques, les
/// monstres, les golems, l'allay et les bêtes du Nether n'y sont pas ; les bêtes des caves sont
/// dans `CAVES`.
///
/// Bornes de survie élargies (décision de Kolann du 16/12/2026, « plages élargies ») : chaque bête
/// survit dans ses biomes d'origine du jeu de base, à toutes les saisons, au coefficient du climat
/// le plus fort (×1,4) et sous une vague moyenne, avec environ 2 °C de marge. Les commentaires
/// gardent les seuils de la vraie bête ; la borne de jeu peut être plus large. Sauf le lapin (48 °C,
/// « pas de lapin sous 50° ») et le dromadaire, qui ne vit pas dans la neige (-19 °C).
type Ligne = (&'static [&'static str], f32, f32, f32, f32, Fourrage);
const ESPECES: &[Ligne] = &[
    // Bovins : zone de neutralité thermique de -5 à 25 °C, stress thermique au-delà (indice THI),
    // mortalité des vagues de chaleur vers 38 °C ; une vache tient -25 °C à l'abri du vent.
    // Revue F9 du lot des feuillus : le jeu fait naître les bêtes de ferme dans la taïga enneigée, où
    // l'aube d'hiver tombe à -47,7 °C à ×1,4 (vague moyenne) : survie à -49 °C.
    (&["minecraft:cow", "minecraft:mooshroom"], 0.0, 24.0, -49.0, 49.0, Fourrage::Foin),
    // Mouton en laine : à l'aise de -10 à 22 °C, résiste à -30 °C ; coup de chaleur vers 38 °C.
    // Revue F9 du lot des feuillus : le jeu fait naître les bêtes de ferme dans la taïga enneigée, où
    // l'aube d'hiver tombe à -47,7 °C à ×1,4 (vague moyenne) : survie à -49 °C.
    (&["minecraft:sheep"], -10.0, 22.0, -49.0, 49.0, Fourrage::Foin),
    // Porc : ne transpire pas ; confort 8 à 26 °C, coups de chaleur mortels dès 35 °C.
    // Revue F9 du lot des feuillus : le jeu fait naître les bêtes de ferme dans la taïga enneigée, où
    // l'aube d'hiver tombe à -47,7 °C à ×1,4 (vague moyenne) : survie à -49 °C.
    (&["minecraft:pig"], 8.0, 26.0, -49.0, 49.0, Fourrage::Legumes),
    // Poule : confort 10 à 28 °C ; mortalité des élevages au-delà de 38 °C, gel des crêtes sous -10.
    // Revue F9 du lot des feuillus : le jeu fait naître les bêtes de ferme dans la taïga enneigée, où
    // l'aube d'hiver tombe à -47,7 °C à ×1,4 (vague moyenne) : survie à -49 °C.
    (&["minecraft:chicken"], 10.0, 28.0, -49.0, 49.0, Fourrage::Grain),
    // Chèvre de montagne (bouquetin, chèvre des Rocheuses) : supporte -35 °C, souffre au-delà de 20.
    (&["minecraft:goat"], -15.0, 20.0, -50.0, 35.0, Fourrage::Foin),
    // Lapin et lièvre : vivent dans la neige (lièvre variable, -35 °C) ; coup de chaleur au-delà de
    // 30 °C, mortel vers 38 à 40 °C (demande de Kolann : « pas de lapin sous 50° »).
    (&["minecraft:rabbit"], -10.0, 25.0, -50.0, 48.0, Fourrage::Legumes),
    // Lama : Andes, à l'aise jusqu'à -15 °C, stress thermique au-delà de 28 à 30 °C.
    (&["minecraft:llama", "minecraft:trader_llama"], -15.0, 28.0, -40.0, 49.0, Fourrage::Foin),
    // Dromadaire : désert chaud, supporte 49 °C à l'ombre, souffre sous 0 °C (demande de Kolann).
    (&["minecraft:camel"], 5.0, 42.0, -19.0, 62.0, Fourrage::Foin),
    // Cheval : zone de neutralité de 5 à 25 °C, supporte -30 °C avec son poil d'hiver.
    (&["minecraft:horse", "minecraft:mule"], -5.0, 28.0, -30.0, 49.0, Fourrage::Foin),
    // Âne : originaire des déserts d'Afrique du Nord, frileux et résistant à la chaleur.
    // Hiver franc des forêts tempérées (décision de Kolann du 16/12/2026) : prairie de montagne -26,0 °C à ×1,4.
    (&["minecraft:donkey"], 0.0, 32.0, -28.0, 49.0, Fourrage::Foin),
    // Renard roux (et polaire) : de la toundra au maquis ; -45 °C pour le renard polaire.
    (&["minecraft:fox"], -20.0, 25.0, -50.0, 38.0, Fourrage::Aucun),
    // Loup : de l'Arctique au désert d'Arabie (loup d'Arabie) ; -45 à 42 °C.
    // Revue F9 : le jeu le fait naître dans les badlands boisées, 52,4 °C l'après-midi d'été à ×1,4.
    (&["minecraft:wolf"], -25.0, 30.0, -50.0, 53.0, Fourrage::Aucun),
    // Ours polaire : souffre au-dessus de 15 °C (demande de Kolann), surchauffe vers 25 °C.
    (&["minecraft:polar_bear"], -40.0, 15.0, -50.0, 31.0, Fourrage::Aucun),
    // Panda géant : forêts de bambous fraîches, idéal 15 à 25 °C, coups de chaleur au-delà de 30.
    (&["minecraft:panda"], 5.0, 28.0, -10.0, 41.0, Fourrage::Aucun),
    // Chat domestique : à l'aise de 5 à 32 °C.
    (&["minecraft:cat"], 5.0, 32.0, -42.0, 42.0, Fourrage::Aucun),
    // Ocelot et perroquet : forêt tropicale, souffrent sous 10 °C (demande de Kolann).
    (&["minecraft:ocelot"], 10.0, 35.0, 0.0, 42.0, Fourrage::Aucun),
    (&["minecraft:parrot"], 10.0, 35.0, 0.0, 42.0, Fourrage::Aucun),
    // Grenouille : marais tempérés et tropicaux ; s'engourdit sous 5 °C.
    // Hiver franc des forêts tempérées (décision de Kolann du 16/12/2026) : marais -20,9 °C à ×1,4.
    (&["minecraft:frog"], 5.0, 30.0, -23.0, 39.0, Fourrage::Aucun),
    // Tortue marine : eaux de plus de 15 °C, engourdie (« cold stunning ») sous 10 °C.
    // Sa plage a l'air des terres qui la bordent (« air du désert », décision de Kolann du
    // 16/12/2026) : une plage de plaine à l'aube d'hiver, ×1,4 et vague de froid, -16,9 °C.
    // Hiver franc des forêts tempérées (décision de Kolann du 16/12/2026) : plage de plaine -23,7 °C à ×1,4 ; l'après-midi d'été y atteint 39,7 °C.
    (&["minecraft:turtle"], 15.0, 32.0, -26.0, 42.0, Fourrage::Aucun),
    // Abeille : vole de 10 à 35 °C, la grappe d'hiver tient jusqu'à -5 °C dehors.
    // Hiver franc des forêts tempérées (décision de Kolann du 16/12/2026) : prairie de montagne -26,0 °C à ×1,4.
    (&["minecraft:bee"], 10.0, 35.0, -28.0, 42.0, Fourrage::Aucun),
    // Tatou : savanes et déserts chauds, très sensible au froid (meurt aux gelées longues).
    (&["minecraft:armadillo"], 15.0, 38.0, -27.0, 55.0, Fourrage::Aucun),
    // Renifleur : bête ancienne, sans biome d'origine ; on lui prête le climat d'une plaine.
    // Hiver franc des forêts tempérées (décision de Kolann du 16/12/2026) : plaine -23,7 °C à ×1,4.
    (&["minecraft:sniffer"], 0.0, 28.0, -26.0, 42.0, Fourrage::Aucun),
];

/// Créatures des caves et du Nether : elles ne souffrent ni du ciel, ni des saisons, ni du climat.
const CAVES: &[&str] = &[
    "minecraft:bat",
    "minecraft:axolotl",
    "minecraft:glow_squid",
    "minecraft:strider",
    "minecraft:hoglin",
];

/// Espèce d'après le type d'entité. `None` : l'entité n'est pas suivie.
pub fn espece(kind: &str) -> Option<Espece> {
    if CAVES.contains(&kind) {
        return Some(Espece {
            confort_bas: -50.0,
            confort_haut: 80.0,
            survie_bas: f32::NEG_INFINITY,
            survie_haut: f32::INFINITY,
            cave: true,
            fourrage: Fourrage::Aucun,
        });
    }
    let &(_, confort_bas, confort_haut, survie_bas, survie_haut, fourrage) =
        ESPECES.iter().find(|l| l.0.contains(&kind))?;
    Some(Espece { confort_bas, confort_haut, survie_bas, survie_haut, cave: false, fourrage })
}

/// Toutes les espèces de la table (pour les tests et la documentation).
pub fn especes() -> impl Iterator<Item = &'static str> {
    ESPECES.iter().flat_map(|l| l.0.iter().copied())
}

impl Espece {
    /// La température est-elle dans la plage de survie ? Une température illisible ne tue pas.
    pub fn survit(&self, t: f32) -> bool {
        !t.is_finite() || (self.survie_bas..=self.survie_haut).contains(&t)
    }
}

/// L'apparition naturelle d'une bête de la table est-elle permise à `t` °C ? Hors de sa plage de
/// survie, non (Kolann, 15/12/2026). Une bête hors table ou des caves apparaît toujours.
pub fn peut_apparaitre(kind: &str, t: f32) -> bool {
    espece(kind).is_none_or(|e| e.cave || e.survit(t))
}

/// Ce que mange l'espèce à la main : sa nourriture du jeu, et les céréales du mod pour les
/// herbivores et les graines du mod pour les poules.
pub fn nourriture_a_la_main(kind: &str, objet: &str) -> bool {
    let Some(e) = espece(kind) else { return false };
    match (kind, e.fourrage) {
        ("minecraft:camel", _) => objet == "minecraft:cactus",
        ("minecraft:horse" | "minecraft:donkey" | "minecraft:mule", _) => matches!(
            objet,
            "minecraft:wheat" | "minecraft:hay_block" | "minecraft:apple" | "minecraft:carrot" | "minecraft:golden_carrot"
                | "realistic_survival:barley" | "realistic_survival:rye"
        ),
        ("minecraft:rabbit", _) => matches!(objet, "minecraft:carrot" | "minecraft:golden_carrot" | "minecraft:dandelion"),
        (_, Fourrage::Foin) => {
            matches!(objet, "minecraft:wheat" | "minecraft:hay_block" | "realistic_survival:barley" | "realistic_survival:rye")
        }
        (_, Fourrage::Grain) => est_du_grain(objet),
        (_, Fourrage::Legumes) => est_un_legume(objet),
        (_, Fourrage::Aucun) => false,
    }
}

/// Le grain que les poules prennent au râtelier.
pub fn est_du_grain(objet: &str) -> bool {
    matches!(
        objet,
        "minecraft:wheat_seeds"
            | "minecraft:melon_seeds"
            | "minecraft:pumpkin_seeds"
            | "minecraft:beetroot_seeds"
            | "minecraft:torchflower_seeds"
            | "minecraft:pitcher_pod"
            | "realistic_survival:barley_seeds"
            | "realistic_survival:rye_seeds"
    )
}

/// Les légumes que les cochons et les lapins prennent au râtelier.
pub fn est_un_legume(objet: &str) -> bool {
    matches!(objet, "minecraft:carrot" | "minecraft:potato" | "minecraft:beetroot")
}

/// La faim d'hiver compte-t-elle pour cette bête ? Seulement pour les bêtes d'élevage d'une espèce
/// qui mange du fourrage, l'hiver de l'Overworld (A1 du lot E). La faune sauvage et les bêtes des
/// caves s'en passent ; le Nether et l'End n'ont pas les saisons de l'Overworld.
pub fn faim_d_hiver(e: &Espece, saison: Saison, elevage: bool, overworld: bool) -> bool {
    !e.cave && overworld && elevage && saison == Saison::Hiver && e.fourrage != Fourrage::Aucun
}

/// Conditions d'une bête sur la période écoulée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conditions {
    pub t: f32,
    pub saison: Saison,
    /// Lumière du ciel sur sa position, ou une étable que le mod tient pour telle (A3) : pièce
    /// chauffée suivie, ou litière ou râtelier à 16 blocs.
    pub ciel: bool,
    /// Faux seulement quand la faim d'hiver compte (`faim_d_hiver`) et que la bête n'a rien trouvé :
    /// ni râtelier garni de son fourrage, ni nourriture donnée à la main dans la journée.
    pub nourrie: bool,
    /// Dans une étable (pièce fermée).
    pub abritee: bool,
    /// Mouton tondu en hiver : perd 10 °C de confort.
    pub tondu: bool,
    /// Couchée sur une litière de paille, sous un toit : jusqu'à +4 °C (§10 B, lot E).
    pub litiere: bool,
}

/// Ce que la litière ajoute au plus à la température d'une bête (§10 B).
pub const CHALEUR_LITIERE: f32 = 4.0;

/// La température que sent la bête : la litière réchauffe de 4 °C au plus, et jamais au-delà du
/// bas de son confort (A4 : elle ne chauffe pas l'été).
pub fn temperature_sentie(e: &Espece, c: &Conditions) -> f32 {
    let bas = bas_du_confort(e, c);
    if c.litiere && c.t < bas { (c.t + CHALEUR_LITIERE).min(bas) } else { c.t }
}

fn bas_du_confort(e: &Espece, c: &Conditions) -> f32 {
    if c.tondu && c.saison == Saison::Hiver { e.confort_bas + 10.0 } else { e.confort_bas }
}

/// Ce qui stresse une bête : un bit par cause (pour son état au clic, E1 du lot E).
pub const CAUSE_FROID: u8 = 1;
pub const CAUSE_CHALEUR: u8 = 2;
pub const CAUSE_FAIM: u8 = 4;
pub const CAUSE_CIEL: u8 = 8;
/// L'air vicié d'une étable close : posé par l'adaptateur (règle du lot C).
pub const CAUSE_AIR: u8 = 16;

/// Les causes de stress de ces conditions.
pub fn causes(e: &Espece, c: &Conditions) -> u8 {
    if e.cave {
        return 0;
    }
    let t = temperature_sentie(e, c);
    let mut b = 0;
    if t < bas_du_confort(e, c) {
        b |= CAUSE_FROID;
    }
    if t > e.confort_haut {
        b |= CAUSE_CHALEUR;
    }
    if !c.nourrie {
        b |= CAUSE_FAIM;
    }
    if !c.ciel {
        b |= CAUSE_CIEL;
    }
    b
}

/// Fait évoluer le stress (0 à 100) sur `jours` jours de jeu.
pub fn stress(e: &Espece, stress: f32, c: &Conditions, jours: f32) -> f32 {
    let bas = bas_du_confort(e, c);
    let t = temperature_sentie(e, c);
    let ecart = if t < bas {
        bas - t
    } else if t > e.confort_haut {
        t - e.confort_haut
    } else {
        0.0
    };
    let mut par_jour = 0.0;
    // 2 points de stress par jour et par degré hors du confort.
    par_jour += ecart * 2.0;
    if !c.nourrie {
        par_jour += 10.0;
    }
    if !e.cave && !c.ciel {
        par_jour += 15.0;
    }
    if par_jour == 0.0 {
        par_jour = if c.abritee { -12.0 } else { -10.0 };
    }
    (stress + par_jour * jours).clamp(0.0, 100.0)
}

/// Points de vie perdus par jour hors de la plage de survie : une vache (10 points) meurt en deux
/// heures de jeu (Kolann : « en quelques heures, pas en quelques jours »).
pub const DEGATS_HORS_SURVIE: f32 = 120.0;

/// Les dégâts par jour que fait le climat seul, hors de la plage de survie.
pub fn degats_hors_survie(e: &Espece, t: f32) -> f32 {
    if e.cave || e.survit(t) { 0.0 } else { DEGATS_HORS_SURVIE }
}

/// Seuil de stress au-delà duquel la bête montre sa détresse (particules, E1).
pub const SEUIL_DETRESSE: f32 = 60.0;

/// Le stress s'active dans un monde trois jours de jeu après sa première activation (A2) : un monde
/// déjà peuplé a le temps de garnir ses râteliers.
pub const GRACE_JOURS: i64 = 3;

/// Le monde est-il encore dans sa grâce ? `debut` : jour de la première activation.
pub fn en_grace(debut: i64, jour: i64) -> bool {
    jour.saturating_sub(debut) < GRACE_JOURS
}

/// Ce que permet le niveau de stress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffetsStress {
    pub reproduction: bool,
    /// Multiplicateur des produits (lait, œufs, laine).
    pub produits: f32,
    /// Cœurs perdus par jour de jeu.
    pub degats_par_jour: f32,
}

pub fn effets(stress: f32) -> EffetsStress {
    // Un NaN ferait échouer chaque comparaison et tomberait dans les dégâts les plus lourds.
    if !stress.is_finite() || stress < 30.0 {
        EffetsStress {
            reproduction: true,
            produits: 1.0,
            degats_par_jour: 0.0,
        }
    } else if stress < 60.0 {
        EffetsStress {
            reproduction: false,
            produits: 0.5,
            degats_par_jour: 0.0,
        }
    } else if stress < 90.0 {
        EffetsStress {
            reproduction: false,
            produits: 0.0,
            degats_par_jour: 2.0,
        }
    } else {
        // 1 cœur toutes les 2 minutes : 10 cœurs par jour de 20 minutes, soit 20 points de vie.
        EffetsStress {
            reproduction: false,
            produits: 0.0,
            degats_par_jour: 20.0,
        }
    }
}

/// La saison permet-elle la reproduction ? `etable_chauffee` : en hiver, à moitié des chances.
/// Les créatures des caves et du Nether ne connaissent pas les saisons.
pub fn reproduction_saison(kind: &str, saison: Saison, etable_chauffee: bool) -> f32 {
    if espece(kind).is_some_and(|e| e.cave) {
        return 1.0;
    }
    match saison {
        Saison::Printemps | Saison::Ete => 1.0,
        Saison::Automne => {
            if matches!(kind, "minecraft:sheep" | "minecraft:goat") {
                1.0
            } else {
                0.0
            }
        }
        Saison::Hiver => {
            if etable_chauffee {
                0.5
            } else {
                0.0
            }
        }
    }
}

/// Ponte des poules selon la saison ; `eclairage` : étable éclairée en hiver.
pub fn ponte(saison: Saison, eclairage: bool) -> f32 {
    match saison {
        Saison::Printemps => 1.2,
        Saison::Ete => 1.0,
        Saison::Automne => 0.6,
        Saison::Hiver => {
            if eclairage {
                0.8
            } else {
                0.3
            }
        }
    }
}

/// Lait des vaches selon la saison.
pub fn lait(saison: Saison) -> f32 {
    match saison {
        Saison::Printemps => 1.2,
        Saison::Ete => 1.0,
        Saison::Automne => 0.7,
        Saison::Hiver => 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::climat::Profil;
    use crate::domaine::reglages::Reglages;

    fn c(t: f32) -> Conditions {
        Conditions {
            t,
            saison: Saison::Ete,
            ciel: true,
            nourrie: true,
            abritee: false,
            tondu: false,
            litiere: false,
        }
    }

    /// Une saison de 28 jours vécue jour par jour à `t` : les points de vie perdus (stress puis
    /// dégâts, et la mort rapide hors de la plage de survie).
    fn saison_vecue(e: &Espece, cond: &Conditions) -> f32 {
        let (mut s, mut perdus) = (0.0, 0.0);
        for _ in 0..28 {
            s = stress(e, s, cond, 1.0);
            perdus += effets(s).degats_par_jour + degats_hors_survie(e, cond.t);
        }
        perdus
    }

    #[test]
    fn la_litiere_rechauffe_de_quatre_degres_jusqu_au_confort() {
        let vache = espece("minecraft:cow").unwrap();
        let froid = c(vache.confort_bas - 4.0);
        assert_eq!(stress(&vache, 0.0, &froid, 1.0), 8.0);
        let couchee = Conditions { litiere: true, ..froid };
        assert_eq!(stress(&vache, 20.0, &couchee, 1.0), 10.0);
        // Elle ne réchauffe que jusqu'au bas du confort, et pas l'été (A4).
        assert_eq!(temperature_sentie(&vache, &Conditions { litiere: true, ..c(-2.0) }), 0.0);
        assert_eq!(temperature_sentie(&vache, &Conditions { litiere: true, ..c(30.0) }), 30.0);
    }

    #[test]
    fn le_stress_baisse_dans_le_confort() {
        let vache = espece("minecraft:cow").unwrap();
        assert_eq!(stress(&vache, 50.0, &c(15.0), 1.0), 40.0);
    }

    #[test]
    fn la_chaleur_stresse_la_vache() {
        let vache = espece("minecraft:cow").unwrap();
        assert_eq!(stress(&vache, 0.0, &c(34.0), 1.0), 20.0);
        assert_eq!(causes(&vache, &c(34.0)), CAUSE_CHALEUR);
    }

    #[test]
    fn la_cave_tue_en_une_semaine() {
        let vache = espece("minecraft:cow").unwrap();
        let cave = Conditions { ciel: false, ..c(12.0) };
        let mut s = 0.0;
        for _ in 0..7 {
            s = stress(&vache, s, &cave, 1.0);
        }
        assert!(s >= 100.0);
        let axolotl = espece("minecraft:axolotl").unwrap();
        assert_eq!(stress(&axolotl, 0.0, &cave, 7.0), 0.0);
    }

    #[test]
    fn l_hiver_sans_fourrage_stresse() {
        let mouton = espece("minecraft:sheep").unwrap();
        let hiver = Conditions { saison: Saison::Hiver, nourrie: false, ..c(0.0) };
        assert_eq!(stress(&mouton, 0.0, &hiver, 1.0), 10.0);
        assert_eq!(causes(&mouton, &hiver), CAUSE_FAIM);
    }

    #[test]
    fn une_saison_d_hiver_selon_la_bete() {
        let vache = espece("minecraft:cow").unwrap();
        // Plaine tempérée l'hiver : 5,5 °C de moyenne.
        let hiver = |nourrie| Conditions { saison: Saison::Hiver, nourrie, ..c(5.5) };
        // Une vache sauvage n'a pas de faim d'hiver : elle passe l'hiver sans perdre un point.
        assert!(!faim_d_hiver(&vache, Saison::Hiver, false, true));
        assert_eq!(saison_vecue(&vache, &hiver(true)), 0.0);
        // Une vache d'élevage sans râtelier ni main qui la nourrit souffre puis meurt (10 points).
        assert!(faim_d_hiver(&vache, Saison::Hiver, true, true));
        assert!(saison_vecue(&vache, &hiver(false)) >= 10.0);
        // Nourrie, elle passe l'hiver.
        assert_eq!(saison_vecue(&vache, &hiver(true)), 0.0);
        // Les bêtes des caves n'ont ni faim d'hiver ni plage.
        let axolotl = espece("minecraft:axolotl").unwrap();
        assert!(!faim_d_hiver(&axolotl, Saison::Hiver, true, true));
        assert_eq!(saison_vecue(&axolotl, &Conditions { saison: Saison::Hiver, ..c(-40.0) }), 0.0);
        // Ni le Nether ni l'End n'ont l'hiver de l'Overworld.
        assert!(!faim_d_hiver(&vache, Saison::Hiver, true, false));
        // La faune sauvage (renard) n'a pas de fourrage : jamais de faim d'hiver.
        assert!(!faim_d_hiver(&espece("minecraft:fox").unwrap(), Saison::Hiver, true, true));
    }

    #[test]
    fn une_vache_sauvage_meurt_dans_un_biome_trop_froid() {
        let vache = espece("minecraft:cow").unwrap();
        // Plaine enneigée l'hiver, -16 °C en moyenne : dans sa survie, mais loin de son confort.
        let neige = Conditions { saison: Saison::Hiver, ..c(-16.0) };
        assert!(saison_vecue(&vache, &neige) >= 10.0, "le stress de climat vaut pour la faune sauvage");
        // Au-delà de sa plage de survie, elle meurt en quelques heures.
        let par_heure = degats_hors_survie(&vache, -55.0) / 24.0;
        assert!(par_heure * 3.0 >= 10.0);
        assert_eq!(degats_hors_survie(&vache, 10.0), 0.0);
    }

    #[test]
    fn hors_de_sa_plage_de_survie_une_bete_n_apparait_pas() {
        assert!(!peut_apparaitre("minecraft:cow", -55.0));
        assert!(peut_apparaitre("minecraft:cow", 10.0));
        assert!(!peut_apparaitre("minecraft:camel", -25.0));
        assert!(peut_apparaitre("minecraft:camel", 45.0));
        assert!(!peut_apparaitre("minecraft:rabbit", 50.0));
        assert!(peut_apparaitre("minecraft:rabbit", -20.0), "le lapin vit dans la neige");
        assert!(!peut_apparaitre("minecraft:polar_bear", 35.0));
        assert!(!peut_apparaitre("minecraft:parrot", -5.0));
        // Hors table, des caves ou une température illisible : rien n'est refusé.
        assert!(peut_apparaitre("minecraft:zombie", -60.0));
        assert!(peut_apparaitre("minecraft:axolotl", -60.0));
        assert!(peut_apparaitre("minecraft:cow", f32::NAN));
    }

    #[test]
    fn le_dromadaire_et_le_lama_n_ont_pas_le_meme_climat() {
        let (dromadaire, lama) = (espece("minecraft:camel").unwrap(), espece("minecraft:llama").unwrap());
        assert!(dromadaire.survit(55.0) && !lama.survit(55.0));
        assert!(lama.survit(-25.0) && !dromadaire.survit(-25.0));
        assert!(espece("minecraft:polar_bear").unwrap().confort_haut <= 15.0);
        assert!(espece("minecraft:ocelot").unwrap().confort_bas >= 10.0);
    }

    /// (espèce, biome d'origine du jeu, température et humidité du biome dans le jeu de base).
    const ORIGINES: &[(&str, &str, f32, f32)] = &[
        ("minecraft:cow", "minecraft:plains", 0.8, 0.4),
        ("minecraft:mooshroom", "minecraft:mushroom_fields", 0.9, 1.0),
        ("minecraft:sheep", "minecraft:plains", 0.8, 0.4),
        ("minecraft:pig", "minecraft:plains", 0.8, 0.4),
        ("minecraft:chicken", "minecraft:plains", 0.8, 0.4),
        ("minecraft:goat", "minecraft:snowy_slopes", -0.3, 0.9),
        ("minecraft:rabbit", "minecraft:desert", 2.0, 0.0),
        ("minecraft:rabbit", "minecraft:snowy_plains", 0.0, 0.5),
        ("minecraft:llama", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:llama", "minecraft:windswept_hills", 0.2, 0.3),
        ("minecraft:trader_llama", "minecraft:plains", 0.8, 0.4),
        ("minecraft:camel", "minecraft:desert", 2.0, 0.0),
        ("minecraft:horse", "minecraft:plains", 0.8, 0.4),
        ("minecraft:mule", "minecraft:plains", 0.8, 0.4),
        ("minecraft:donkey", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:fox", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:fox", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:wolf", "minecraft:forest", 0.7, 0.8),
        ("minecraft:wolf", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:polar_bear", "minecraft:snowy_plains", 0.0, 0.5),
        ("minecraft:panda", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:cat", "minecraft:plains", 0.8, 0.4),
        ("minecraft:cat", "minecraft:snowy_plains", 0.0, 0.5),
        ("minecraft:ocelot", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:parrot", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:frog", "minecraft:swamp", 0.8, 0.9),
        ("minecraft:turtle", "minecraft:beach", 0.8, 0.4),
        ("minecraft:bee", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:armadillo", "minecraft:badlands", 2.0, 0.0),
        ("minecraft:sniffer", "minecraft:plains", 0.8, 0.4),
    ];

    #[test]
    fn chaque_espece_vit_dans_son_biome_d_origine_a_la_saison_douce() {
        let origines = ORIGINES;
        // Aux normales réelles (×1, facile) : la difficulté normale et difficile élargit les écarts
        // (compte rendu du lot « amplitudes » pour ce qui en sort).
        let r = Reglages::aux_normales();
        for &(kind, biome, t_vanilla, humidite) in origines {
            let e = espece(kind).unwrap();
            let p = Profil::du_biome(biome, t_vanilla, humidite, t_vanilla, &r);
            // La saison douce : celle dont la moyenne est la plus proche du milieu du confort.
            let milieu = (e.confort_bas + e.confort_haut) / 2.0;
            let moyenne = p
                .saisons
                .iter()
                .map(|s| p.moyenne + s)
                .min_by(|a, b| (a - milieu).abs().total_cmp(&(b - milieu).abs()))
                .unwrap();
            // Le jour moyen dans le confort ; l'aube (rayonnement nocturne compris) et l'après-midi
            // dans la survie.
            assert!((e.confort_bas..=e.confort_haut).contains(&moyenne), "{kind} en {biome} : {moyenne}");
            let (aube, apres_midi) = (moyenne - p.amplitude - p.rayonnement, moyenne + p.amplitude);
            assert!(e.survit(aube) && e.survit(apres_midi), "{kind} en {biome} : {aube} à {apres_midi}");
        }
        // Toutes les espèces de la table ont leur biome d'origine dans l'essai.
        for kind in especes() {
            assert!(origines.iter().any(|o| o.0 == kind), "{kind} sans biome d'origine");
            let e = espece(kind).unwrap();
            assert!(e.survie_bas < e.confort_bas && e.confort_bas < e.confort_haut && e.confort_haut < e.survie_haut);
        }
    }

    /// Les autres biomes où le jeu de base fait naître ces bêtes, pour l'essai des saisons extrêmes
    /// (décision de Kolann du 16/12/2026 : plages élargies).
    const AUTRES_ORIGINES: &[(&str, &str, f32, f32)] = &[
        ("minecraft:cow", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:cow", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:cow", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:cow", "minecraft:windswept_hills", 0.2, 0.3),
        ("minecraft:cow", "minecraft:swamp", 0.8, 0.9),
        ("minecraft:sheep", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:sheep", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:sheep", "minecraft:windswept_hills", 0.2, 0.3),
        ("minecraft:sheep", "minecraft:meadow", 0.5, 0.8),
        ("minecraft:pig", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:pig", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:pig", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:chicken", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:chicken", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:chicken", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:horse", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:donkey", "minecraft:plains", 0.8, 0.4),
        ("minecraft:donkey", "minecraft:meadow", 0.5, 0.8),
        ("minecraft:rabbit", "minecraft:badlands", 2.0, 0.0),
        ("minecraft:rabbit", "minecraft:snowy_slopes", -0.3, 0.9),
        ("minecraft:rabbit", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:rabbit", "minecraft:grove", -0.2, 0.8),
        ("minecraft:rabbit", "minecraft:meadow", 0.5, 0.8),
        ("minecraft:armadillo", "minecraft:savanna", 2.0, 0.0),
        ("minecraft:armadillo", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:panda", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:polar_bear", "minecraft:ice_spikes", 0.0, 0.5),
        ("minecraft:wolf", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:wolf", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:fox", "minecraft:grove", -0.2, 0.8),
        ("minecraft:ocelot", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:bee", "minecraft:plains", 0.8, 0.4),
        ("minecraft:bee", "minecraft:meadow", 0.5, 0.8),
        // Une plage a l'air des terres qui la bordent (`climat::profil_du_lieu`) : celle d'une plaine.
        ("minecraft:turtle", "minecraft:plains", 0.8, 0.4),
        // Revue F9 du lot des feuillus : les autres biomes où le jeu de base les fait naître
        // (`OverworldBiomes`, apparitions naturelles), pics et collines venteuses compris.
        ("minecraft:cow", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:cow", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:cow", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:cow", "minecraft:windswept_forest", 0.2, 0.3),
        ("minecraft:cow", "minecraft:windswept_gravelly_hills", 0.2, 0.3),
        ("minecraft:cow", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:cow", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:cow", "minecraft:sparse_jungle", 0.95, 0.8),
        ("minecraft:cow", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:cow", "minecraft:forest", 0.7, 0.8),
        ("minecraft:cow", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:cow", "minecraft:birch_forest", 0.6, 0.6),
        ("minecraft:cow", "minecraft:old_growth_birch_forest", 0.6, 0.6),
        ("minecraft:cow", "minecraft:dark_forest", 0.7, 0.8),
        ("minecraft:cow", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:sheep", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:sheep", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:sheep", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:sheep", "minecraft:windswept_forest", 0.2, 0.3),
        ("minecraft:sheep", "minecraft:windswept_gravelly_hills", 0.2, 0.3),
        ("minecraft:sheep", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:sheep", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:sheep", "minecraft:sparse_jungle", 0.95, 0.8),
        ("minecraft:sheep", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:sheep", "minecraft:forest", 0.7, 0.8),
        ("minecraft:sheep", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:sheep", "minecraft:birch_forest", 0.6, 0.6),
        ("minecraft:sheep", "minecraft:old_growth_birch_forest", 0.6, 0.6),
        ("minecraft:sheep", "minecraft:dark_forest", 0.7, 0.8),
        ("minecraft:sheep", "minecraft:swamp", 0.8, 0.9),
        ("minecraft:sheep", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:sheep", "minecraft:jungle", 0.95, 0.9),
        ("minecraft:pig", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:pig", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:pig", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:pig", "minecraft:windswept_hills", 0.2, 0.3),
        ("minecraft:pig", "minecraft:windswept_forest", 0.2, 0.3),
        ("minecraft:pig", "minecraft:windswept_gravelly_hills", 0.2, 0.3),
        ("minecraft:pig", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:pig", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:pig", "minecraft:sparse_jungle", 0.95, 0.8),
        ("minecraft:pig", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:pig", "minecraft:forest", 0.7, 0.8),
        ("minecraft:pig", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:pig", "minecraft:birch_forest", 0.6, 0.6),
        ("minecraft:pig", "minecraft:old_growth_birch_forest", 0.6, 0.6),
        ("minecraft:pig", "minecraft:dark_forest", 0.7, 0.8),
        ("minecraft:pig", "minecraft:swamp", 0.8, 0.9),
        ("minecraft:pig", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:chicken", "minecraft:snowy_taiga", -0.5, 0.4),
        ("minecraft:chicken", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:chicken", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:chicken", "minecraft:windswept_hills", 0.2, 0.3),
        ("minecraft:chicken", "minecraft:windswept_forest", 0.2, 0.3),
        ("minecraft:chicken", "minecraft:windswept_gravelly_hills", 0.2, 0.3),
        ("minecraft:chicken", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:chicken", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:chicken", "minecraft:sparse_jungle", 0.95, 0.8),
        ("minecraft:chicken", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:chicken", "minecraft:forest", 0.7, 0.8),
        ("minecraft:chicken", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:chicken", "minecraft:birch_forest", 0.6, 0.6),
        ("minecraft:chicken", "minecraft:old_growth_birch_forest", 0.6, 0.6),
        ("minecraft:chicken", "minecraft:dark_forest", 0.7, 0.8),
        ("minecraft:chicken", "minecraft:swamp", 0.8, 0.9),
        ("minecraft:chicken", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:pig", "minecraft:cherry_grove", 0.5, 0.8),
        ("minecraft:sheep", "minecraft:cherry_grove", 0.5, 0.8),
        ("minecraft:rabbit", "minecraft:cherry_grove", 0.5, 0.8),
        ("minecraft:llama", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:llama", "minecraft:windswept_forest", 0.2, 0.3),
        ("minecraft:llama", "minecraft:windswept_gravelly_hills", 0.2, 0.3),
        ("minecraft:wolf", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:wolf", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:wolf", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:wolf", "minecraft:grove", -0.2, 0.8),
        ("minecraft:wolf", "minecraft:wooded_badlands", 2.0, 0.0),
        ("minecraft:rabbit", "minecraft:taiga", 0.25, 0.8),
        ("minecraft:rabbit", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:rabbit", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:rabbit", "minecraft:flower_forest", 0.7, 0.8),
        ("minecraft:rabbit", "minecraft:ice_spikes", 0.0, 0.5),
        ("minecraft:fox", "minecraft:old_growth_pine_taiga", 0.3, 0.8),
        ("minecraft:fox", "minecraft:old_growth_spruce_taiga", 0.25, 0.8),
        ("minecraft:goat", "minecraft:frozen_peaks", -0.7, 0.9),
        ("minecraft:goat", "minecraft:jagged_peaks", -0.7, 0.9),
        ("minecraft:polar_bear", "minecraft:frozen_ocean", 0.0, 0.5),
        ("minecraft:armadillo", "minecraft:eroded_badlands", 2.0, 0.0),
        ("minecraft:armadillo", "minecraft:wooded_badlands", 2.0, 0.0),
        ("minecraft:armadillo", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:horse", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:horse", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:horse", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:donkey", "minecraft:sunflower_plains", 0.8, 0.4),
        ("minecraft:donkey", "minecraft:savanna_plateau", 2.0, 0.0),
        ("minecraft:donkey", "minecraft:windswept_savanna", 2.0, 0.0),
        ("minecraft:frog", "minecraft:mangrove_swamp", 0.8, 0.9),
        ("minecraft:parrot", "minecraft:sparse_jungle", 0.95, 0.8),
        ("minecraft:parrot", "minecraft:bamboo_jungle", 0.95, 0.9),
        ("minecraft:ocelot", "minecraft:sparse_jungle", 0.95, 0.8),
    ];

    #[test]
    fn les_betes_d_origine_aux_saisons_extremes_selon_la_difficulte() {
        // Aube claire du cœur de l'hiver sous une vague de froid moyenne, et après-midi clair du cœur
        // de l'été sous une vague de chaleur moyenne (comptées pour moitié sous les tropiques), dans
        // chaque biome d'origine, au niveau de la mer, à ×1 (facile), ×1,2 (normale) et ×1,4
        // (difficile). Décision de Kolann du 16/12/2026 (« plages élargies ») : chaque bête y survit,
        // sauf le lapin, qui ne supporte toujours pas 50 °C (sa borne reste à 48 °C) : il meurt les
        // après-midi d'été du désert et des badlands. Ce test fige cette liste, sur tous les biomes où
        // le jeu de base fait naître chaque bête (revue F9 du lot des feuillus).
        use crate::domaine::climat::{AIR_SURFACE_MAX, AIR_SURFACE_MIN, PART_VAGUE_TROPIQUES, RAYONNEMENT_NOCTURNE};
        use crate::domaine::saisons::famille_du_biome;
        // Milieu des vagues tirées par `meteo::vague_de_la_saison` : hiver -6 à -11, été 5 à 9.
        const VAGUE_FROID: f32 = -8.5;
        const VAGUE_CHAUD: f32 = 7.0;
        let attendues: [(f32, &[&str]); 3] = [
            (1.0, &["rabbit desert chaud"]),
            (1.2, &["rabbit desert chaud", "rabbit badlands chaud"]),
            (1.4, &["rabbit desert chaud", "rabbit badlands chaud"]),
        ];
        let court = |id: &str| id.trim_start_matches("minecraft:").to_string();
        for (k, attendu) in attendues {
            let r = Reglages { amplitude_saisons: Some(k), amplitude_jour_nuit: Some(k), ..Reglages::default() };
            let mut sorties = Vec::new();
            for &(kind, biome, t_vanilla, humidite) in ORIGINES.iter().chain(AUTRES_ORIGINES) {
                let e = espece(kind).unwrap();
                let p = Profil::du_biome(biome, t_vanilla, humidite, t_vanilla, &r);
                let part = if famille_du_biome(biome, t_vanilla).chaleur_tropicale() { PART_VAGUE_TROPIQUES } else { 1.0 };
                let surplus = (p.rayonnement - RAYONNEMENT_NOCTURNE) / std::f32::consts::PI;
                let hiver = p.saisons.iter().copied().fold(f32::INFINITY, f32::min);
                let ete = p.saisons.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let aube = (p.moyenne + hiver - p.amplitude - p.rayonnement + surplus + VAGUE_FROID * part)
                    .clamp(AIR_SURFACE_MIN, AIR_SURFACE_MAX);
                let apres_midi =
                    (p.moyenne + ete + p.amplitude + surplus + VAGUE_CHAUD * part).clamp(AIR_SURFACE_MIN, AIR_SURFACE_MAX);
                if !e.survit(aube) {
                    sorties.push(format!("{} {} froid", court(kind), court(biome)));
                }
                if !e.survit(apres_midi) {
                    sorties.push(format!("{} {} chaud", court(kind), court(biome)));
                }
            }
            assert_eq!(sorties, attendu, "x{k}");
        }
        // Le réalisme reste ailleurs : un dromadaire meurt dans la neige, un lapin à 50 °C.
        assert!(!espece("minecraft:camel").unwrap().survit(-25.0));
        assert!(!espece("minecraft:rabbit").unwrap().survit(50.0));
    }

    #[test]
    fn la_grace_dure_trois_jours() {
        assert!(en_grace(10, 12));
        assert!(!en_grace(10, 13));
        assert!(en_grace(i64::MAX, 0));
    }

    #[test]
    fn la_nourriture_a_la_main_selon_l_espece() {
        assert!(nourriture_a_la_main("minecraft:cow", "minecraft:wheat"));
        assert!(nourriture_a_la_main("minecraft:chicken", "realistic_survival:rye_seeds"));
        assert!(nourriture_a_la_main("minecraft:pig", "minecraft:beetroot"));
        assert!(nourriture_a_la_main("minecraft:camel", "minecraft:cactus"));
        assert!(!nourriture_a_la_main("minecraft:camel", "minecraft:wheat"));
        assert!(!nourriture_a_la_main("minecraft:fox", "minecraft:sweet_berries"));
        assert!(!nourriture_a_la_main("minecraft:pig", "minecraft:wheat"));
    }

    #[test]
    fn les_seuils_de_stress() {
        assert!(effets(10.0).reproduction);
        assert_eq!(effets(45.0).produits, 0.5);
        assert_eq!(effets(95.0).degats_par_jour, 20.0);
        assert_eq!(reproduction_saison("minecraft:cow", Saison::Automne, false), 0.0);
        assert_eq!(reproduction_saison("minecraft:sheep", Saison::Automne, false), 1.0);
    }

    #[test]
    fn un_stress_non_fini_n_a_aucun_effet() {
        let neutre = EffetsStress { reproduction: true, produits: 1.0, degats_par_jour: 0.0 };
        assert_eq!(effets(f32::NAN), neutre);
        assert_eq!(effets(f32::INFINITY), neutre);
    }

    #[test]
    fn les_betes_des_caves_et_du_nether_ignorent_les_saisons() {
        for kind in ["minecraft:axolotl", "minecraft:strider", "minecraft:hoglin"] {
            assert_eq!(reproduction_saison(kind, Saison::Hiver, false), 1.0, "{kind}");
            assert_eq!(reproduction_saison(kind, Saison::Automne, false), 1.0, "{kind}");
        }
        assert_eq!(reproduction_saison("minecraft:cow", Saison::Hiver, false), 0.0);
        assert_eq!(reproduction_saison("minecraft:cow", Saison::Automne, false), 0.0);
    }
}
