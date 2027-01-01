//! Nutrition en quatre groupes (§10).

/// Glucides, protéines, végétaux, graisses.
pub const GROUPES: [&str; 4] = ["glucides", "protéines", "végétaux", "graisses"];

/// Sous ce pourcentage, un groupe est en manque (`malus`) ; à 0, le manque double.
pub const SEUIL_CARENCE: f32 = 20.0;
/// Au-dessus de ce pourcentage dans les quatre groupes, le joueur est bien nourri (cœur doré).
pub const SEUIL_BIEN_NOURRI: f32 = 60.0;
/// Part de l'apport retirée à chaque répétition d'un aliment parmi les derniers repas.
pub const PERTE_REPETITION: f32 = 0.2;
/// Derniers repas retenus pour compter les répétitions.
pub const REPAS_RETENUS: usize = 5;
/// Les groupes dont le manque a un effet en jeu (minage, coups, froid) ; les végétaux ne
/// comptent que pour le cœur doré.
pub const EFFET_DU_MANQUE: [bool; 4] = [true, true, false, true];

#[derive(Clone, Debug, PartialEq)]
pub struct Nutrition {
    /// Quatre jauges de 0 à 100.
    pub jauges: [f32; 4],
    /// Derniers repas (identifiants), le plus récent à la fin ; 5 au plus.
    pub derniers: Vec<String>,
}

impl Default for Nutrition {
    fn default() -> Self {
        Nutrition {
            jauges: [70.0; 4],
            derniers: Vec::new(),
        }
    }
}

/// Apport d'un aliment dans chaque groupe.
pub fn apport(id: &str) -> Option<[f32; 4]> {
    // Le jus de fruits du mod nourrit les végétaux, comme les fruits (§9.2, lot B).
    if let Some(nom) = id.strip_prefix("realistic_survival:") {
        return Some(match nom {
            "fruit_juice" => [6.0, 0.0, 12.0, 0.0],
            // Les réserves du lot E (§10 C) : le fromage est riche en graisses ; la viande salée,
            // séchée ou fumée nourrit comme la cuite ; les fruits secs comme les fruits.
            "cheese" => [2.0, 12.0, 0.0, 20.0],
            "salted_meat" | "smoked_meat" => [0.0, 22.0, 0.0, 12.0],
            "jerky" => [0.0, 20.0, 0.0, 6.0],
            "salted_fish" | "smoked_fish" => [0.0, 18.0, 0.0, 8.0],
            "dried_fruit" => [8.0, 0.0, 10.0, 0.0],
            "preserves" => [10.0, 0.0, 14.0, 0.0],
            _ => return None,
        });
    }
    let nom = id.strip_prefix("minecraft:")?;
    Some(match nom {
        "bread" => [25.0, 0.0, 0.0, 0.0],
        "cookie" => [8.0, 0.0, 0.0, 4.0],
        "cake" => [20.0, 4.0, 0.0, 10.0],
        "pumpkin_pie" => [15.0, 4.0, 10.0, 6.0],
        "baked_potato" => [20.0, 0.0, 6.0, 0.0],
        "potato" | "poisonous_potato" => [10.0, 0.0, 4.0, 0.0],
        "carrot" | "golden_carrot" => [4.0, 0.0, 15.0, 0.0],
        "beetroot" => [4.0, 0.0, 12.0, 0.0],
        "apple" | "golden_apple" | "enchanted_golden_apple" => [6.0, 0.0, 12.0, 0.0],
        "melon_slice" | "sweet_berries" | "glow_berries" | "chorus_fruit" => [3.0, 0.0, 8.0, 0.0],
        "dried_kelp" => [0.0, 2.0, 8.0, 0.0],
        "honey_bottle" => [15.0, 0.0, 0.0, 0.0],
        "cooked_beef" | "cooked_porkchop" | "cooked_mutton" => [0.0, 25.0, 0.0, 15.0],
        "beef" | "porkchop" | "mutton" => [0.0, 15.0, 0.0, 10.0],
        "cooked_chicken" | "cooked_rabbit" => [0.0, 22.0, 0.0, 5.0],
        "chicken" | "rabbit" => [0.0, 12.0, 0.0, 3.0],
        "cooked_cod" | "cooked_salmon" => [0.0, 20.0, 0.0, 8.0],
        "cod" | "salmon" | "tropical_fish" | "pufferfish" => [0.0, 10.0, 0.0, 4.0],
        "rotten_flesh" | "spider_eye" => [0.0, 5.0, 0.0, 2.0],
        "mushroom_stew" => [0.0, 4.0, 15.0, 0.0],
        "beetroot_soup" => [4.0, 0.0, 18.0, 0.0],
        "rabbit_stew" => [10.0, 15.0, 12.0, 6.0],
        "suspicious_stew" => [0.0, 4.0, 12.0, 0.0],
        "milk_bucket" => [4.0, 8.0, 0.0, 10.0],
        _ => return None,
    })
}

/// Ce que l'aliment rapporterait maintenant : chaque répétition parmi les derniers repas retire
/// `PERTE_REPETITION` de l'apport. Seul calcul de cette règle (repas et infobulle).
pub fn apport_effectif(n: &Nutrition, id: &str) -> Option<[f32; 4]> {
    let a = apport(id)?;
    let repetitions = n.derniers.iter().filter(|d| d.as_str() == id).count() as f32;
    let facteur = (1.0 - PERTE_REPETITION * repetitions).max(0.0);
    Some(a.map(|v| v * facteur))
}

/// Mange un aliment : chaque répétition parmi les 5 derniers repas retire 20 % de l'apport.
pub fn manger(n: &mut Nutrition, id: &str) -> bool {
    manger_en_partie(n, id, 1.0)
}

/// Mange un aliment dont seule la part `part` (0 à 1) nourrit : un aliment avarié nourrit à moitié
/// (§10 C, `conservation::PART_AVARIE`).
pub fn manger_en_partie(n: &mut Nutrition, id: &str, part: f32) -> bool {
    let Some(a) = apport_effectif(n, id) else { return false };
    let part = if part.is_finite() { part.clamp(0.0, 1.0) } else { 1.0 };
    for (jauge, apport) in n.jauges.iter_mut().zip(a) {
        *jauge = (*jauge + apport * part).min(100.0);
    }
    n.derniers.push(id.to_string());
    if n.derniers.len() > REPAS_RETENUS {
        n.derniers.remove(0);
    }
    true
}

/// Les jauges baissent d'un point toutes les `secondes_par_point` secondes.
pub fn digerer(n: &mut Nutrition, dt: f32, secondes_par_point: f32, multiplicateur: f32) {
    let perte = dt * multiplicateur / secondes_par_point.max(1.0);
    for j in &mut n.jauges {
        *j = (*j - perte).max(0.0);
    }
}

/// Malus d'une jauge basse : 0 (aucun), 1 (sous 20) ou 2 (à 0).
pub fn malus(valeur: f32) -> u8 {
    if valeur <= 0.0 {
        2
    } else if valeur < SEUIL_CARENCE {
        1
    } else {
        0
    }
}

/// Les quatre jauges au-dessus de 60.
pub fn bien_nourri(n: &Nutrition) -> bool {
    n.jauges.iter().all(|j| *j > SEUIL_BIEN_NOURRI)
}

/// Graisses en manque, module nutrition actif : les frissons viennent plus tôt (§10, `corps`).
pub fn graisses_basses(nutrition_active: bool, jauges: &[f32; 4]) -> bool {
    nutrition_active && malus(jauges[3]) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_steak_donne_proteines_et_graisses() {
        let mut n = Nutrition {
            jauges: [0.0; 4],
            derniers: vec![],
        };
        assert!(manger(&mut n, "minecraft:cooked_beef"));
        assert_eq!(n.jauges, [0.0, 25.0, 0.0, 15.0]);
    }

    #[test]
    fn manger_toujours_la_meme_chose_rapporte_moins() {
        let mut n = Nutrition {
            jauges: [0.0; 4],
            derniers: vec![],
        };
        manger(&mut n, "minecraft:bread");
        manger(&mut n, "minecraft:bread");
        assert_eq!(n.jauges[0], 45.0);
        for _ in 0..10 {
            manger(&mut n, "minecraft:bread");
        }
        assert_eq!(n.derniers.len(), 5);
    }

    #[test]
    fn le_jus_de_fruits_nourrit_les_vegetaux() {
        let a = apport("realistic_survival:fruit_juice").unwrap();
        assert!(a[2] > 0.0);
        assert_eq!(apport("realistic_survival:salt"), None);
    }

    #[test]
    fn le_fromage_est_riche_en_graisses_et_l_avarie_nourrit_a_moitie() {
        let f = apport("realistic_survival:cheese").unwrap();
        assert!(f[3] >= f[1] && f[3] >= f[0] && f[3] >= f[2]);
        for id in ["salted_meat", "salted_fish", "smoked_meat", "smoked_fish", "jerky", "dried_fruit", "preserves"] {
            assert!(apport(&format!("realistic_survival:{id}")).is_some(), "{id}");
        }
        let mut n = Nutrition { jauges: [0.0; 4], derniers: vec![] };
        assert!(manger_en_partie(&mut n, "minecraft:cooked_beef", crate::domaine::conservation::PART_AVARIE));
        assert_eq!(n.jauges, [0.0, 12.5, 0.0, 7.5]);
        let mut n = Nutrition { jauges: [0.0; 4], derniers: vec![] };
        assert!(manger_en_partie(&mut n, "minecraft:cooked_beef", f32::NAN));
        assert_eq!(n.jauges, [0.0, 25.0, 0.0, 15.0]);
    }

    #[test]
    fn l_apport_effectif_compte_les_repetitions() {
        let mut n = Nutrition { jauges: [0.0; 4], derniers: vec![] };
        assert_eq!(apport_effectif(&n, "minecraft:bread"), Some([25.0, 0.0, 0.0, 0.0]));
        manger(&mut n, "minecraft:bread");
        assert_eq!(apport_effectif(&n, "minecraft:bread"), Some([20.0, 0.0, 0.0, 0.0]));
        assert_eq!(apport_effectif(&n, "minecraft:stone"), None);
    }

    #[test]
    fn les_jauges_baissent_lentement() {
        let mut n = Nutrition::default();
        digerer(&mut n, 300.0, 300.0, 1.0);
        assert_eq!(n.jauges, [69.0; 4]);
        assert!(bien_nourri(&n));
        assert_eq!(malus(10.0), 1);
        assert_eq!(malus(0.0), 2);
    }
}
