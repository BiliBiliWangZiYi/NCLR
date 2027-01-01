//! La cheminée et le poêle (§8.2 de la conception, lot C du 15/12/2026) : leur combustible.
//!
//! Leur chaleur et leur fumée sont dans la table des blocs (`thermique::source_du_nom`). Ici,
//! seulement ce qui brûle : on charge le foyer de bois ou de charbon, il brûle une charge après
//! l'autre et s'éteint vide ; et ce que le jeu fait, chaque seconde, d'un foyer qu'il suit.
//!
//! L'état du foyer est celui du bloc : `lit` (allumé) et `charge` (0 à `CHARGES_MAX`). Les
//! secondes de la charge en cours sont gardées par le jeu dans une pièce jointe du niveau.

/// Les deux foyers du mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foyer {
    /// +12 °C pour toute la pièce ; il lui faut un conduit vers le ciel, sinon elle fume.
    Cheminee,
    /// +10 °C pour toute la pièce, sans fumée, plus économe (§8.2 : « plus efficace que la cheminée »).
    Poele,
}

pub const CHEMINEE: &str = "realistic_survival:fireplace";
pub const POELE: &str = "realistic_survival:stove";

impl Foyer {
    pub fn de(id: &str) -> Option<Foyer> {
        match id {
            CHEMINEE => Some(Foyer::Cheminee),
            POELE => Some(Foyer::Poele),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Foyer::Cheminee => CHEMINEE,
            Foyer::Poele => POELE,
        }
    }

    /// Durée d'une charge, en secondes de jeu : le poêle fait durer son bois une fois et demie plus.
    pub fn secondes_par_charge(self) -> u32 {
        match self {
            Foyer::Cheminee => 60,
            Foyer::Poele => 90,
        }
    }
}

/// Un foyer plein tient 16 charges : 16 min pour la cheminée, 24 pour le poêle (revue E13).
pub const CHARGES_MAX: u8 = 16;

/// Ce que vaut un objet tenu pour le foyer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combustible {
    /// Il apporte tant de charges : le charbon 4, une bûche 2, une planche 1, un bloc de charbon
    /// remplit le foyer.
    Charges(u8),
    /// Le bois du Nether ne brûle pas, dans le jeu comme ici.
    BoisDuNether,
    /// Trop petit pour faire une charge : bâton, dalle de bois.
    TropPetit,
}

/// Les bois du jeu, pour reconnaître les petits morceaux (dalles).
const BOIS: [&str; 12] = [
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo",
    "crimson", "warped",
];

/// Ce que vaut l'objet `id` pour le foyer ; `None` : rien à voir avec le feu (le clic suit son cours).
pub fn combustible(id: &str) -> Option<Combustible> {
    let nom = id.strip_prefix("minecraft:")?;
    if matches!(nom, "coal" | "charcoal") {
        return Some(Combustible::Charges(4));
    }
    if nom == "coal_block" {
        return Some(Combustible::Charges(CHARGES_MAX));
    }
    let bois = nom.ends_with("_log")
        || nom.ends_with("_wood")
        || nom.ends_with("_stem")
        || nom.ends_with("_hyphae")
        || nom.ends_with("_planks")
        || nom == "bamboo_block";
    if (nom.starts_with("crimson") || nom.starts_with("warped") || nom.contains("_crimson") || nom.contains("_warped"))
        && (bois || nom.ends_with("_slab"))
    {
        return Some(Combustible::BoisDuNether);
    }
    if nom.ends_with("_log") || nom.ends_with("_wood") || nom == "bamboo_block" {
        return Some(Combustible::Charges(2));
    }
    if nom.ends_with("_planks") {
        return Some(Combustible::Charges(1));
    }
    let dalle_de_bois = nom
        .strip_suffix("_slab")
        .is_some_and(|b| BOIS.contains(&b) || b == "bamboo_mosaic");
    if nom == "stick" || dalle_de_bois {
        return Some(Combustible::TropPetit);
    }
    None
}

/// Les charges qu'apporte un combustible accepté, ou `None`.
pub fn charges_du_combustible(id: &str) -> Option<u8> {
    match combustible(id)? {
        Combustible::Charges(n) => Some(n),
        _ => None,
    }
}

/// Ce que donne le combustible ajouté : la nouvelle charge, ou `None` si le foyer n'a pas la place.
pub fn charger(charge: u8, apport: u8) -> Option<u8> {
    let n = charge.min(CHARGES_MAX).checked_add(apport)?;
    (n <= CHARGES_MAX && apport > 0).then_some(n)
}

/// L'état d'un foyer lu sur le bloc : allumé, charges. Une valeur illisible compte pour zéro.
pub fn lire(lit: Option<&str>, charge: Option<&str>) -> (bool, u8) {
    let charge = charge.and_then(|c| c.parse::<u8>().ok()).unwrap_or(0).min(CHARGES_MAX);
    (lit == Some("true") && charge > 0, charge)
}

/// Les valeurs de la propriété `charge`, pour déclarer le bloc.
pub fn valeurs_de_charge() -> Vec<String> {
    (0..=CHARGES_MAX).map(|n| n.to_string()).collect()
}

/// Du feu pendant `secondes` : les secondes de la charge en cours et la charge qui reste. `brule` :
/// secondes déjà brûlées de la charge en cours. Renvoie (nouvelles secondes brûlées, nouvelle charge).
pub fn bruler(foyer: Foyer, charge: u8, brule: u32, secondes: u32) -> (u32, u8) {
    let mut charge = charge.min(CHARGES_MAX);
    let mut brule = brule.saturating_add(secondes);
    let duree = foyer.secondes_par_charge();
    while charge > 0 && brule >= duree {
        brule -= duree;
        charge -= 1;
    }
    if charge == 0 {
        brule = 0;
    }
    (brule, charge)
}

/// Secondes de feu qui restent dans le foyer.
pub fn secondes_restantes(foyer: Foyer, charge: u8, brule: u32) -> u32 {
    (charge.min(CHARGES_MAX) as u32 * foyer.secondes_par_charge()).saturating_sub(brule)
}

// ---------------------------------------------------------------- le suivi par le jeu

/// Au plus tant de foyers allumés suivis, tous niveaux confondus. Au-delà, un foyer de plus ne
/// s'allume pas (revue S5 : un foyer non suivi brûlerait sans user son bois).
pub const MAX_FOYERS: usize = 512;

/// Un foyer suivi de plus est-il permis, `suivis` l'étant déjà ?
pub fn peut_suivre(suivis: usize) -> bool {
    suivis < MAX_FOYERS
}

/// Ce que le jeu voit d'un foyer suivi, à sa seconde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vu {
    /// Son chunk n'est pas chargé : on ne sait rien, il attend.
    Decharge,
    /// Plus de foyer ici (cassé, poussé, remplacé) ou foyer éteint.
    Parti,
    Allume { foyer: Foyer, charge: u8 },
}

/// Ce que le jeu fait d'un foyer suivi après sa seconde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suite {
    /// Il reste suivi avec ces secondes brûlées ; `charge` : la charge à écrire sur le bloc si
    /// elle a changé.
    Garder { brule: u32, charge: Option<u8> },
    /// Il sort du suivi ; `eteindre` : le bloc est à écrire éteint et vide.
    Oublier { eteindre: bool },
}

/// La seconde d'un foyer suivi (revue F2 et S5) : un chunk déchargé garde ses secondes brûlées ;
/// un foyer parti sort du suivi ; un foyer allumé brûle, et s'éteint vide.
pub fn seconde_de_foyer(vu: Vu, brule: u32, secondes: u32) -> Suite {
    match vu {
        Vu::Decharge => Suite::Garder { brule, charge: None },
        Vu::Parti => Suite::Oublier { eteindre: false },
        Vu::Allume { foyer, charge } => {
            let (brule, reste) = bruler(foyer, charge, brule, secondes);
            if reste == 0 {
                Suite::Oublier { eteindre: true }
            } else {
                Suite::Garder { brule, charge: (reste != charge).then_some(reste) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bois_et_charbon_chargent_le_foyer() {
        assert_eq!(charges_du_combustible("minecraft:coal"), Some(4));
        assert_eq!(charges_du_combustible("minecraft:charcoal"), Some(4));
        assert_eq!(charges_du_combustible("minecraft:coal_block"), Some(CHARGES_MAX));
        assert_eq!(charges_du_combustible("minecraft:oak_log"), Some(2));
        assert_eq!(charges_du_combustible("minecraft:stripped_birch_wood"), Some(2));
        assert_eq!(charges_du_combustible("minecraft:spruce_planks"), Some(1));
        assert_eq!(combustible("minecraft:crimson_stem"), Some(Combustible::BoisDuNether));
        assert_eq!(combustible("minecraft:stripped_warped_hyphae"), Some(Combustible::BoisDuNether));
        assert_eq!(combustible("minecraft:warped_planks"), Some(Combustible::BoisDuNether));
        assert_eq!(combustible("minecraft:stick"), Some(Combustible::TropPetit));
        assert_eq!(combustible("minecraft:oak_slab"), Some(Combustible::TropPetit));
        assert_eq!(combustible("minecraft:stone_slab"), None);
        assert_eq!(combustible("minecraft:dirt"), None);
        assert_eq!(combustible("autre:oak_log"), None);
        assert_eq!(charger(0, 4), Some(4));
        assert_eq!(charger(14, 2), Some(16));
        assert_eq!(charger(14, 4), None);
        assert_eq!(charger(200, 1), None);
        assert_eq!(charger(3, 0), None);
        assert_eq!(charger(0, CHARGES_MAX), Some(CHARGES_MAX));
    }

    #[test]
    fn le_foyer_brule_une_charge_apres_l_autre_et_le_poele_dure_plus() {
        assert_eq!(bruler(Foyer::Cheminee, 2, 0, 59), (59, 2));
        assert_eq!(bruler(Foyer::Cheminee, 2, 59, 1), (0, 1));
        assert_eq!(bruler(Foyer::Cheminee, 1, 59, 1), (0, 0));
        assert_eq!(bruler(Foyer::Poele, 1, 59, 1), (60, 1));
        assert_eq!(bruler(Foyer::Cheminee, 0, 10, 1), (0, 0));
        // Une nuit de 10 minutes d'un coup.
        assert_eq!(bruler(Foyer::Cheminee, 16, 30, 600), (30, 6));
        assert_eq!(secondes_restantes(Foyer::Cheminee, CHARGES_MAX, 0), 960);
        assert_eq!(secondes_restantes(Foyer::Poele, CHARGES_MAX, 0), 1440);
        assert_eq!(secondes_restantes(Foyer::Poele, 1, 100), 0);
    }

    #[test]
    fn l_etat_du_bloc_se_relit_tel_qu_il_a_ete_ecrit() {
        assert_eq!(lire(Some("true"), Some("3")), (true, 3));
        assert_eq!(lire(Some("true"), Some("0")), (false, 0));
        assert_eq!(lire(Some("false"), Some("5")), (false, 5));
        assert_eq!(lire(None, Some("x")), (false, 0));
        assert_eq!(lire(Some("true"), Some("99")), (true, CHARGES_MAX));
        assert_eq!(valeurs_de_charge().len(), CHARGES_MAX as usize + 1);
        assert_eq!(Foyer::de(CHEMINEE), Some(Foyer::Cheminee));
        assert_eq!(Foyer::de("minecraft:furnace"), None);
        assert_eq!(Foyer::de("autre:stove"), None);
    }

    #[test]
    fn un_foyer_suivi_garde_ses_secondes_quand_son_chunk_dort() {
        // Revue F2 : un chunk déchargé ne fait pas oublier le foyer ni ses secondes brûlées.
        assert_eq!(seconde_de_foyer(Vu::Decharge, 42, 1), Suite::Garder { brule: 42, charge: None });
        assert_eq!(seconde_de_foyer(Vu::Parti, 42, 1), Suite::Oublier { eteindre: false });
        let allume = Vu::Allume { foyer: Foyer::Cheminee, charge: 2 };
        assert_eq!(seconde_de_foyer(allume, 10, 1), Suite::Garder { brule: 11, charge: None });
        assert_eq!(seconde_de_foyer(allume, 59, 1), Suite::Garder { brule: 0, charge: Some(1) });
        let dernier = Vu::Allume { foyer: Foyer::Cheminee, charge: 1 };
        assert_eq!(seconde_de_foyer(dernier, 59, 1), Suite::Oublier { eteindre: true });
        // Le plafond du suivi.
        assert!(peut_suivre(MAX_FOYERS - 1));
        assert!(!peut_suivre(MAX_FOYERS));
    }
}
