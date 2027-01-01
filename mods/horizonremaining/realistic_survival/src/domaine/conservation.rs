//! Fraîcheur des vivres (§10 C). Calculée quand on regarde, mange ou déplace un aliment : chaque
//! minute dans l'inventaire du joueur, à l'ouverture et à la fermeture d'un coffre (lot E,
//! 15/12/2026).
//!
//! Un aliment porte son **âge effectif** (jours à vitesse 1), la date où il a été vu pour la
//! dernière fois, la température d'alors et ses heures passées sous 0 °C dans un conteneur. Le temps
//! écoulé depuis compte à la plus basse des deux températures, celle d'alors et celle de maintenant
//! (approximation acceptée, risque R7). Le temps se compte en jours du calendrier : la nuit dormie
//! compte (A6).

/// Famille d'aliments, pour sa durée et sa vitesse de vieillissement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Famille {
    ViandeCrue,
    ViandeCuite,
    Lait,
    Fruit,
    Racine,
    Pain,
    Grain,
    Citrouille,
    Oeuf,
    /// Fromage, aliments séchés, salés, fumés, conserves : les réserves transformées (lot E).
    Reserve,
}

/// Un jour de jeu, en tics.
pub const TICS_PAR_JOUR: f32 = 24_000.0;

/// Fumage : ×5 la durée ; séchage : ×6 ; salaison : ×10 (cahier §10 C).
pub const FACTEUR_FUME: f32 = 5.0;
pub const FACTEUR_SECHE: f32 = 6.0;
pub const FACTEUR_SALE: f32 = 10.0;

/// Durées de base en jours, que les réserves multiplient.
const VIANDE_CRUE: f32 = 3.0;
const VIANDE_CUITE: f32 = 5.0;
const FRUIT: f32 = 6.0;

/// Famille et durée de base, en jours.
pub fn duree(id: &str) -> Option<(Famille, f32)> {
    if let Some(nom) = id.strip_prefix("realistic_survival:") {
        return Some(match nom {
            // Céréales en grain et farine (lot D et E).
            "barley" | "rye" | "barley_seeds" | "rye_seeds" => (Famille::Grain, 60.0),
            // La farine se garde quatre mois au sec (E19 du lot E).
            "flour" => (Famille::Grain, 120.0),
            "cheese" => (Famille::Reserve, 40.0),
            "dried_fruit" => (Famille::Reserve, FRUIT * FACTEUR_SECHE),
            "jerky" => (Famille::Reserve, VIANDE_CRUE * FACTEUR_SECHE),
            "salted_meat" | "salted_fish" => (Famille::Reserve, VIANDE_CRUE * FACTEUR_SALE),
            "smoked_meat" | "smoked_fish" => (Famille::Reserve, VIANDE_CUITE * FACTEUR_FUME),
            "preserves" => (Famille::Reserve, 120.0),
            _ => return None,
        });
    }
    let nom = id.strip_prefix("minecraft:")?;
    Some(match nom {
        "beef" | "porkchop" | "mutton" | "chicken" | "rabbit" | "cod" | "salmon"
        | "tropical_fish" => (Famille::ViandeCrue, VIANDE_CRUE),
        "cooked_beef" | "cooked_porkchop" | "cooked_mutton" | "cooked_chicken"
        | "cooked_rabbit" | "cooked_cod" | "cooked_salmon" => (Famille::ViandeCuite, VIANDE_CUITE),
        "milk_bucket" => (Famille::Lait, 2.0),
        "apple" | "sweet_berries" | "glow_berries" | "melon_slice" | "melon" => {
            (Famille::Fruit, FRUIT)
        }
        "carrot" | "potato" | "beetroot" => (Famille::Racine, 20.0),
        "bread" => (Famille::Pain, 6.0),
        "wheat" | "wheat_seeds" => (Famille::Grain, 60.0),
        "pumpkin" => (Famille::Citrouille, 40.0),
        "egg" => (Famille::Oeuf, 15.0),
        _ => return None,
    })
}

/// Vitesse de vieillissement selon la température du lieu de stockage. Une pièce froide se bâtit
/// avec de la glace (§8.5) : le mod n'a pas de bloc de glacière, seule la température compte.
///
/// Règles validées par Kolann (17/12/2026) : de 0 à 8 °C, le réfrigérateur, la conservation la
/// plus longue d'un aliment non congelé (×0,2) ; de 8 à 14 °C, la cave (×0,5, ×0,25 pour les
/// racines). Sous 0 °C, un aliment pas encore congelé vieillit comme au réfrigérateur : la
/// congélation elle-même est réglée par `vieillir`.
pub fn vitesse(famille: Famille, t: f32) -> f32 {
    match regime(t) {
        Regime::Congelation | Regime::Refrigerateur => VITESSE_REFRIGERATEUR,
        // Cellier ou cave, vers 12 °C.
        Regime::Cave if famille == Famille::Racine => 0.25,
        Regime::Cave => 0.5,
        Regime::Tempere => 1.0,
        Regime::Chaud => 1.5,
    }
}

/// Le régime d'un lieu de stockage selon sa température : la seule définition des seuils, pour
/// le vieillissement et pour le titre d'un conteneur ouvert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    /// Sous 0 °C : un aliment rangé dans un conteneur s'y congèle.
    Congelation,
    /// De 0 à 8 °C.
    Refrigerateur,
    /// De 8 à 14 °C.
    Cave,
    /// De 14 à 26 °C, et une température illisible.
    Tempere,
    /// Au-dessus de 26 °C.
    Chaud,
}

/// Le haut de la cave, et le début de la chaleur, en °C.
pub const CAVE_MAX: f32 = 14.0;
pub const TEMPERE_MAX: f32 = 26.0;

/// Le régime à `t` °C. Une température illisible compte comme une pièce tempérée.
pub fn regime(t: f32) -> Regime {
    if !t.is_finite() {
        Regime::Tempere
    } else if t < 0.0 {
        Regime::Congelation
    } else if t <= REFRIGERATEUR_MAX {
        Regime::Refrigerateur
    } else if t <= CAVE_MAX {
        Regime::Cave
    } else if t <= TEMPERE_MAX {
        Regime::Tempere
    } else {
        Regime::Chaud
    }
}

/// Le haut du réfrigérateur, en °C : de 0 à 8 °C, la conservation la plus longue.
pub const REFRIGERATEUR_MAX: f32 = 8.0;
/// Un aliment au réfrigérateur vieillit cinq fois moins vite.
pub const VITESSE_REFRIGERATEUR: f32 = 0.2;

/// Le lieu fait-il froid au sens du gel (sous 0 °C) ? Une température illisible n'est pas du froid.
pub fn froid(t: f32) -> bool {
    regime(t) == Regime::Congelation
}

/// Deux températures font-elles vieillir cet aliment de la même façon ? Congelé, seul compte d'être
/// sous 0 °C ou au-dessus (le froid le garde, la chaleur le décongèle) ; sinon, même vitesse et
/// même côté de 0 °C (le froid d'un conteneur congèle).
pub fn meme_regime(famille: Famille, congele: bool, a: f32, b: f32) -> bool {
    froid(a) == froid(b) && (congele || vitesse(famille, a) == vitesse(famille, b))
}

/// Heures cumulées sous 0 °C qu'il faut, dans un conteneur, pour qu'un aliment se congèle (A5 du
/// lot E). L'inventaire du joueur ne congèle jamais : il le porte contre lui.
pub const HEURES_POUR_GELER: f32 = 6.0;

/// Heures hors du froid (au-dessus de 0 °C, dans l'inventaire ou un conteneur) qu'il faut pour
/// qu'un aliment congelé se décongèle ; deux fois moins près d'un feu.
pub const HEURES_POUR_DEGELER: f32 = 2.0;

/// Près d'un feu, la décongélation va deux fois plus vite.
pub const DEGEL_PRES_DU_FEU: f32 = 2.0;

/// Borne des heures lues sur un objet : une valeur hostile ne casse rien.
const HEURES_MAX: f32 = 10_000.0;

/// L'aliment est-il congelé ? Congelé, il ne vieillit plus et ne se mange pas.
pub fn gele(gel_heures: f32) -> bool {
    gel_heures.is_finite() && gel_heures >= HEURES_POUR_GELER
}

/// Des heures lues sur un objet : absentes, négatives, NaN ou démesurées, ramenées à une valeur sûre.
pub fn heures_lues(h: f32) -> f32 {
    if h.is_finite() { h.clamp(0.0, HEURES_MAX) } else { 0.0 }
}

/// Des heures de dégel lues sur un objet, bornées à la durée du dégel.
pub fn degel_lu(h: f32) -> f32 {
    heures_lues(h).min(HEURES_POUR_DEGELER)
}

/// Fraîcheur restante, de 1 (frais) à 0 (avarié), après `age` jours à vitesse 1.
pub fn fraicheur(age_effectif: f32, duree: f32) -> f32 {
    (1.0 - age_effectif / duree.max(0.01)).clamp(0.0, 1.0)
}

/// L'âge lu dans un objet, borné : une valeur absente, négative, NaN ou démesurée (objet retouché)
/// ne casse rien. Au-delà de 10 000 jours, tout est avarié de toute façon.
pub fn age_lu(age: f32) -> f32 {
    if age.is_finite() { age.clamp(0.0, 10_000.0) } else { 0.0 }
}

/// Ce qu'un aliment devient après un passage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vieilli {
    pub age: f32,
    /// Heures cumulées sous 0 °C dans un conteneur ; `HEURES_POUR_GELER` ou plus : congelé.
    pub gel: f32,
    /// Heures passées hors du froid depuis que l'aliment est congelé (0 s'il ne l'est pas).
    pub degel: f32,
}

impl Vieilli {
    /// Un aliment frais, jamais passé au froid.
    pub const FRAIS: Vieilli = Vieilli { age: 0.0, gel: 0.0, degel: 0.0 };

    /// Est-il congelé ?
    pub fn congele(&self) -> bool {
        gele(self.gel)
    }
}

/// Le lieu d'un passage : sa température, un conteneur (où l'on congèle) ou l'inventaire (où
/// l'on ne congèle pas), et un feu tout proche (qui décongèle deux fois plus vite).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lieu {
    pub t: f32,
    pub conteneur: bool,
    pub feu: bool,
}

impl Lieu {
    pub fn inventaire(t: f32) -> Lieu {
        Lieu { t, conteneur: false, feu: false }
    }
    pub fn conteneur(t: f32) -> Lieu {
        Lieu { t, conteneur: true, feu: false }
    }
}

/// La température d'un passage : la plus basse de celle d'avant (notée sur l'objet) et de celle
/// de maintenant (E16 du lot E) ; une valeur illisible est ignorée.
pub fn temperature_du_passage(avant: Option<f32>, maintenant: f32) -> f32 {
    match avant.filter(|t| t.is_finite()) {
        Some(a) if maintenant.is_finite() => a.min(maintenant),
        Some(a) => a,
        None => maintenant,
    }
}

/// Ce que devient `id` après `tics` passés en `lieu` depuis qu'on l'a vu, partant de `avant`. Un
/// écart négatif (monde rechargé, horloge revenue en arrière) ne rajeunit rien. Règles validées par
/// Kolann le 17/12/2026 :
/// - au-dessus de 0 °C, l'aliment non congelé vieillit à `vitesse` ;
/// - sous 0 °C dans l'inventaire, il vieillit comme au réfrigérateur et ne congèle pas ;
/// - sous 0 °C dans un conteneur, il compte ses heures de froid : les 6 premières (cumulées) au
///   rythme du réfrigérateur, puis il est congelé ; la pomme de terre congelée est perdue ;
/// - congelé, il ne vieillit plus. Au-dessus de 0 °C (inventaire ou conteneur), il se décongèle
///   en 2 heures (1 près d'un feu), puis vieillit de nouveau, ses heures de froid remises à zéro.
///   Sous 0 °C, il le reste : dans un conteneur, le dégel commencé repart de zéro ; dans
///   l'inventaire, porté contre soi, il est seulement suspendu.
/// - ses heures de froid s'arrêtent à `HEURES_POUR_GELER` une fois congelé : deux piles congelées
///   du même aliment s'empilent.
pub fn vieillir(id: &str, avant: Vieilli, tics: i64, lieu: Lieu) -> Option<Vieilli> {
    let (famille, d) = duree(id)?;
    let age = age_lu(avant.age);
    let gel = heures_lues(avant.gel);
    let degel = degel_lu(avant.degel);
    let heures = tics.max(0) as f32 / TICS_PAR_JOUR * 24.0;
    let t = lieu.t;
    if gele(gel) {
        let gel = HEURES_POUR_GELER;
        if froid(t) {
            // Au froid, il reste congelé ; dans un conteneur, le dégel commencé repart de zéro.
            return Some(Vieilli { age, gel, degel: if lieu.conteneur { 0.0 } else { degel } });
        }
        let rythme = if lieu.feu { DEGEL_PRES_DU_FEU } else { 1.0 };
        let reste = (HEURES_POUR_DEGELER - degel) / rythme;
        if heures < reste {
            return Some(Vieilli { age, gel, degel: degel + heures * rythme });
        }
        let apres = (heures - reste) / 24.0;
        return Some(Vieilli { age: age_lu(age + apres * vitesse(famille, t)), gel: 0.0, degel: 0.0 });
    }
    if !(froid(t) && lieu.conteneur) {
        return Some(Vieilli { age: age_lu(age + heures / 24.0 * vitesse(famille, t)), gel, degel: 0.0 });
    }
    // Les heures avant la congélation comptent comme au réfrigérateur ; congelé, plus rien.
    let gel_apres = (gel + heures).min(HEURES_POUR_GELER);
    let avant_gel = (HEURES_POUR_GELER - gel).max(0.0).min(heures);
    let age = age + avant_gel / 24.0 * VITESSE_REFRIGERATEUR;
    let age = if id == "minecraft:potato" && gele(gel_apres) { age.max(d) } else { age };
    Some(Vieilli { age: age_lu(age), gel: gel_apres, degel: 0.0 })
}

/// Un objet qui se gâte sans se manger (grain, graines, farine, œufs, citrouille) : gâté, il ne sert
/// plus qu'au compost (A7 du lot E).
pub fn comestible(id: &str) -> bool {
    duree(id).is_some_and(|(f, _)| !matches!(f, Famille::Grain | Famille::Citrouille | Famille::Oeuf))
}

/// Écart d'âge en dessous duquel un objet n'est pas réécrit (S11 du lot E) : 0,01 jour, 14 secondes.
pub const ECART_REECRITURE: f32 = 0.01;

/// Les jours affichés dans l'infobulle, par tranches : d'un jour sous 20 jours de garde, de cinq
/// au-delà (E13 du lot E) ; les piles d'âges voisins se lisent pareil.
pub fn jours_affiches(id: &str, restant: f32) -> Option<u32> {
    let (_, d) = duree(id)?;
    let r = if restant.is_finite() { restant.max(0.0) } else { 0.0 };
    let pas = if d < 20.0 { 1.0 } else { 5.0 };
    Some(((r / pas).floor() * pas) as u32)
}

/// L'aliment est-il avarié ?
pub fn avarie(id: &str, age: f32) -> bool {
    duree(id).is_some_and(|(_, d)| fraicheur(age_lu(age), d) <= 0.0)
}

/// Jours qui restent à vitesse 1 avant que l'aliment ne soit avarié (0 s'il l'est).
pub fn jours_restants(id: &str, age: f32) -> Option<f32> {
    duree(id).map(|(_, d)| (d - age_lu(age)).max(0.0))
}

/// Un aliment avarié ne nourrit qu'à moitié, et rend malade (§10 C, gravité de
/// `maladie::GRAVITE_AVARIE`).
pub const PART_AVARIE: f32 = 0.5;

/// Deux piles du même aliment se réunissent quand leurs âges diffèrent de moins d'un jour ; la plus
/// vieille l'emporte (comme deux eaux mêlées, lot B). Au-delà, elles restent à part : une viande
/// fraîche ne se gâte pas d'un coup au contact d'une vieille.
pub const ECART_FUSION: f32 = 1.0;

/// L'âge de deux piles réunies, ou `None` si elles restent à part.
pub fn reunir(a: f32, b: f32) -> Option<f32> {
    let (a, b) = (age_lu(a), age_lu(b));
    ((a - b).abs() <= ECART_FUSION).then_some(a.max(b))
}

/// Les âges de plusieurs piles d'un même aliment, rapprochés : chaque pile prend l'âge de la plus
/// vieille dont elle est à moins de `ECART_FUSION` jours, pour que les piles se réunissent. Rendu
/// dans l'ordre reçu.
pub fn harmoniser(ages: &[f32]) -> Vec<f32> {
    let mut ordre: Vec<usize> = (0..ages.len()).collect();
    ordre.sort_by(|a, b| age_lu(ages[*b]).total_cmp(&age_lu(ages[*a])));
    let mut rendu: Vec<f32> = ages.iter().map(|a| age_lu(*a)).collect();
    let mut chef: Option<f32> = None;
    for i in ordre {
        let a = age_lu(ages[i]);
        match chef.and_then(|c| reunir(c, a).map(|_| c)) {
            Some(c) => rendu[i] = c,
            None => chef = Some(a),
        }
    }
    rendu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_piles_proches_prennent_l_age_de_la_plus_vieille() {
        assert_eq!(harmoniser(&[0.2, 3.0, 0.9, 2.5, 6.0]), vec![0.9, 3.0, 0.9, 3.0, 6.0]);
        assert_eq!(harmoniser(&[]), Vec::<f32>::new());
        assert_eq!(harmoniser(&[f32::NAN, 0.5]), vec![0.5, 0.5]);
    }

    #[test]
    fn la_cave_conserve_les_racines() {
        assert_eq!(vitesse(Famille::Racine, 12.0), 0.25);
        assert_eq!(vitesse(Famille::ViandeCrue, 12.0), 0.5);
        assert_eq!(vitesse(Famille::ViandeCrue, 30.0), 1.5);
        assert_eq!(vitesse(Famille::ViandeCrue, f32::NAN), 1.0);
    }

    #[test]
    fn le_refrigerateur_de_0_a_8_degres_conserve_cinq_fois_plus_longtemps() {
        for t in [0.0, 3.0, 8.0, -0.5, -15.0] {
            assert_eq!(vitesse(Famille::ViandeCrue, t), 0.2, "{t}");
            assert_eq!(vitesse(Famille::Racine, t), 0.2, "{t}");
        }
        // Juste au-dessus de 8 °C, c'est la cave.
        assert_eq!(vitesse(Famille::ViandeCrue, 8.1), 0.5);
        // C'est la conservation la plus longue d'un aliment non congelé, racines comprises.
        for f in [Famille::ViandeCrue, Famille::Racine, Famille::Fruit] {
            assert!((9..=40).all(|t| vitesse(f, t as f32) > VITESSE_REFRIGERATEUR));
        }
        // Un jour au réfrigérateur : un cinquième de jour.
        let v = vieillir("minecraft:beef", Vieilli::FRAIS, TICS_PAR_JOUR as i64, Lieu::conteneur(4.0)).unwrap();
        assert!((v.age - 0.2).abs() < 1e-6 && !v.congele());
    }

    #[test]
    fn meme_regime_separe_le_froid_du_refrigerateur() {
        let f = Famille::ViandeCrue;
        assert!(meme_regime(f, false, 3.0, 6.0));
        assert!(meme_regime(f, false, -5.0, -1.0));
        // Même vitesse, mais l'un congèle et l'autre décongèle.
        assert!(!meme_regime(f, false, -5.0, 3.0) && !meme_regime(f, true, -5.0, 3.0));
        assert!(!meme_regime(f, false, 3.0, 12.0));
        // Congelé, de 12 à 20 °C ne change rien : il dégèle pareil.
        assert!(meme_regime(f, true, 12.0, 20.0));
        assert!(!froid(f32::NAN) && froid(-0.1) && !froid(0.0));
    }

    #[test]
    fn les_seuils_des_regimes() {
        assert_eq!(regime(-0.1), Regime::Congelation);
        assert_eq!(regime(0.0), Regime::Refrigerateur);
        assert_eq!(regime(8.0), Regime::Refrigerateur);
        assert_eq!(regime(8.1), Regime::Cave);
        assert_eq!(regime(14.0), Regime::Cave);
        assert_eq!(regime(20.0), Regime::Tempere);
        assert_eq!(regime(26.5), Regime::Chaud);
        assert_eq!(regime(f32::NAN), Regime::Tempere);
        assert_eq!((degel_lu(f32::NAN), degel_lu(9.0)), (0.0, HEURES_POUR_DEGELER));
    }

    #[test]
    fn la_viande_crue_tient_trois_jours() {
        let (_, d) = duree("minecraft:beef").unwrap();
        assert_eq!(fraicheur(1.5, d), 0.5);
        assert_eq!(fraicheur(4.0, d), 0.0);
        assert!(gele(6.0) && !gele(5.9) && !gele(f32::NAN));
        assert_eq!((heures_lues(f32::NAN), heures_lues(-1.0), heures_lues(3.0)), (0.0, 0.0, 3.0));
    }

    #[test]
    fn les_reserves_gardent_plus_longtemps() {
        // Cahier §10 C : fumé ×5, séché ×6, salé ×10, conserve 120 jours, fromage 40 ; farine 120 (E19).
        assert_eq!(duree("realistic_survival:smoked_meat").unwrap().1, 25.0);
        assert_eq!(duree("realistic_survival:jerky").unwrap().1, 18.0);
        assert_eq!(duree("realistic_survival:dried_fruit").unwrap().1, 36.0);
        assert_eq!(duree("realistic_survival:salted_fish").unwrap().1, 30.0);
        assert_eq!(duree("realistic_survival:preserves").unwrap().1, 120.0);
        assert_eq!(duree("realistic_survival:flour").unwrap().1, 120.0);
        assert_eq!(duree("realistic_survival:cheese").unwrap().1, 40.0);
        assert!(duree("realistic_survival:salt").is_none());
        assert!(duree("minecraft:stone").is_none());
    }

    fn age(id: &str, avant: Vieilli, tics: i64, lieu: Lieu) -> Vieilli {
        vieillir(id, avant, tics, lieu).unwrap()
    }

    const JOUR: i64 = TICS_PAR_JOUR as i64;
    const HEURE: i64 = JOUR / 24;

    #[test]
    fn un_steak_vieillit_selon_le_lieu() {
        let a = |a, tics, t| age("minecraft:beef", Vieilli { age: a, ..Vieilli::FRAIS }, tics, Lieu::inventaire(t)).age;
        // Un jour à 20 °C : un jour de plus ; à 12 °C (cave) un demi.
        assert_eq!(a(0.0, JOUR, 20.0), 1.0);
        assert_eq!(a(0.0, JOUR, 12.0), 0.5);
        // L'horloge revenue en arrière ne rajeunit rien ; un âge hostile est borné.
        assert_eq!(a(2.0, -JOUR, 20.0), 2.0);
        assert_eq!(a(f32::NAN, 0, 20.0), 0.0);
        assert_eq!(a(-3.0, 0, 20.0), 0.0);
        assert_eq!(vieillir("minecraft:stone", Vieilli::FRAIS, JOUR, Lieu::conteneur(20.0)), None);
    }

    #[test]
    fn la_congelation_demande_six_heures_dans_un_conteneur_et_epargne_l_inventaire() {
        // Dans l'inventaire, sous 0 °C : réfrigérateur (×0,2), aucune heure de froid, jamais congelé.
        let v = age("minecraft:potato", Vieilli::FRAIS, JOUR, Lieu::inventaire(-10.0));
        assert_eq!((v.age, v.gel), (0.2, 0.0));
        assert!(!avarie("minecraft:potato", v.age) && !v.congele());
        // Dans un coffre : 5 heures sous 0 °C ne congèlent pas la pomme de terre…
        let v = age("minecraft:potato", Vieilli::FRAIS, 5 * HEURE, Lieu::conteneur(-10.0));
        assert!(!v.congele() && !avarie("minecraft:potato", v.age));
        // … la sixième, cumulée, la congèle : elle est perdue, comme avant.
        let v = age("minecraft:potato", v, HEURE, Lieu::conteneur(-10.0));
        assert!(v.congele() && avarie("minecraft:potato", v.age));
        // Décongelée, elle reste perdue.
        let v = age("minecraft:potato", v, 3 * HEURE, Lieu::inventaire(20.0));
        assert!(!v.congele() && avarie("minecraft:potato", v.age));
        // La carotte congelée ne s'abîme pas.
        let v = age("minecraft:carrot", Vieilli { gel: 10.0, ..Vieilli::FRAIS }, HEURE, Lieu::conteneur(-1.0));
        assert!(v.congele() && !avarie("minecraft:carrot", v.age));
    }

    #[test]
    fn congele_l_age_reste_fige_meme_sous_moins_vingt() {
        // 6 heures au rythme du réfrigérateur, puis plus rien, sur un jour comme sur un an.
        let un_jour = age("minecraft:beef", Vieilli::FRAIS, JOUR, Lieu::conteneur(-10.0));
        assert!(un_jour.congele());
        assert!((un_jour.age - 0.25 * 0.2).abs() < 1e-6, "{}", un_jour.age);
        let un_an = age("minecraft:beef", un_jour, 365 * JOUR, Lieu::conteneur(-25.0));
        assert_eq!(un_an.age, un_jour.age);
        assert!(un_an.congele() && !avarie("minecraft:beef", un_an.age));
        // Sorti dans l'inventaire au froid, il reste congelé sans vieillir.
        let dehors = age("minecraft:beef", un_an, JOUR, Lieu::inventaire(-8.0));
        assert_eq!((dehors.age, dehors.congele()), (un_an.age, true));
        // Une fois congelé, ses heures de froid s'arrêtent à 6 : deux piles congelées s'empilent.
        assert_eq!((un_jour.gel, un_an.gel), (HEURES_POUR_GELER, HEURES_POUR_GELER));
    }

    #[test]
    fn la_decongelation_prend_deux_heures_hors_du_froid() {
        let congele = Vieilli { age: 1.0, gel: HEURES_POUR_GELER, degel: 0.0 };
        // Une heure et demie à 20 °C : toujours congelé, l'âge n'a pas bougé.
        let v = age("minecraft:beef", congele, 3 * HEURE / 2, Lieu::inventaire(20.0));
        assert!(v.congele() && v.age == 1.0 && (v.degel - 1.5).abs() < 1e-4, "{v:?}");
        // Une demi-heure de plus : décongelé, ses heures de froid remises à zéro.
        let v = age("minecraft:beef", v, HEURE / 2, Lieu::inventaire(20.0));
        assert!(!v.congele() && v.gel == 0.0 && v.degel == 0.0 && (v.age - 1.0).abs() < 1e-4, "{v:?}");
        // En une fois, 2 heures pour décongeler puis 22 qui vieillissent à 20 °C.
        let v = age("minecraft:beef", congele, JOUR, Lieu::conteneur(20.0));
        assert!(!v.congele() && (v.age - (1.0 + 22.0 / 24.0)).abs() < 1e-4, "{v:?}");
        // Au réfrigérateur aussi : au-dessus de 0 °C, c'est hors du froid.
        assert!(!age("minecraft:beef", congele, 2 * HEURE, Lieu::conteneur(3.0)).congele());
        // Près d'un feu, une heure suffit.
        let feu = Lieu { feu: true, ..Lieu::inventaire(15.0) };
        assert!(!age("minecraft:beef", congele, HEURE, feu).congele());
        assert!(age("minecraft:beef", congele, HEURE, Lieu::inventaire(15.0)).congele());
        // Un dégel commencé repart de zéro quand l'aliment retourne au froid d'un conteneur…
        let v = age("minecraft:beef", congele, HEURE, Lieu::inventaire(20.0));
        let w = age("minecraft:beef", v, HEURE, Lieu::conteneur(-5.0));
        assert!(w.congele() && w.degel == 0.0);
        // … et n'est que suspendu dans l'inventaire au froid : une minute dehors n'efface rien.
        let w = age("minecraft:beef", v, HEURE, Lieu::inventaire(-5.0));
        assert!(w.congele() && (w.degel - 1.0).abs() < 1e-4);
        assert!(!age("minecraft:beef", w, HEURE, Lieu::inventaire(20.0)).congele());
        // Une température illisible compte comme une pièce tempérée : il dégèle.
        assert!(!age("minecraft:beef", congele, 2 * HEURE, Lieu::inventaire(f32::NAN)).congele());
    }

    #[test]
    fn un_vieil_aliment_gele_d_une_ancienne_sauvegarde_se_lit_sans_casser() {
        // Avant le 17/12/2026, un aliment portait `gel` sans `degel` : il est congelé, garde son âge,
        // et se décongèle normalement.
        let ancien = Vieilli { age: 0.7, gel: 9.5, degel: 0.0 };
        assert!(ancien.congele());
        assert_eq!(age("minecraft:cooked_beef", ancien, JOUR, Lieu::conteneur(-3.0)).age, 0.7);
        assert!(!age("minecraft:cooked_beef", ancien, 2 * HEURE, Lieu::inventaire(18.0)).congele());
        // Des heures hostiles (NaN, négatives, démesurées) ne cassent rien.
        for h in [f32::NAN, -4.0, f32::INFINITY, 1e30] {
            let v = age("minecraft:beef", Vieilli { age: 0.5, gel: h, degel: h }, HEURE, Lieu::conteneur(5.0));
            assert!(v.age.is_finite() && v.gel.is_finite() && v.degel.is_finite(), "{h} : {v:?}");
        }
    }

    #[test]
    fn la_plus_basse_des_deux_temperatures_compte() {
        assert_eq!(temperature_du_passage(Some(4.0), 20.0), 4.0);
        assert_eq!(temperature_du_passage(Some(25.0), 20.0), 20.0);
        assert_eq!(temperature_du_passage(None, 20.0), 20.0);
        assert_eq!(temperature_du_passage(Some(f32::NAN), 20.0), 20.0);
    }

    #[test]
    fn le_grain_et_les_oeufs_ne_se_mangent_pas() {
        for id in ["minecraft:wheat", "minecraft:egg", "minecraft:pumpkin", "realistic_survival:flour", "minecraft:wheat_seeds"] {
            assert!(!comestible(id), "{id}");
        }
        assert!(comestible("minecraft:beef") && comestible("realistic_survival:cheese"));
        assert!(!comestible("minecraft:stone"));
    }

    #[test]
    fn les_jours_s_affichent_par_tranches() {
        assert_eq!(jours_affiches("minecraft:beef", 2.7), Some(2));
        assert_eq!(jours_affiches("realistic_survival:preserves", 118.2), Some(115));
        assert_eq!(jours_affiches("realistic_survival:preserves", 116.0), Some(115));
        assert_eq!(jours_affiches("realistic_survival:preserves", f32::NAN), Some(0));
        assert_eq!(jours_affiches("minecraft:stone", 3.0), None);
    }

    #[test]
    fn avarie_et_jours_restants() {
        assert!(!avarie("minecraft:beef", 2.9));
        assert!(avarie("minecraft:beef", 3.0));
        assert_eq!(jours_restants("minecraft:beef", 1.0), Some(2.0));
        assert_eq!(jours_restants("minecraft:beef", 7.0), Some(0.0));
    }

    #[test]
    fn deux_piles_proches_se_reunissent_la_plus_vieille_l_emporte() {
        assert_eq!(reunir(0.2, 0.9), Some(0.9));
        assert_eq!(reunir(1.5, 0.5), Some(1.5));
        assert_eq!(reunir(0.0, 2.5), None);
    }
}
