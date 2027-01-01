//! Cultures selon la température, le gel, la chaleur et les caves (§10 A).

/// Plage de température d'une culture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plage {
    pub optimum_bas: f32,
    pub optimum_haut: f32,
    pub arret_bas: f32,
    pub arret_haut: f32,
    pub gel: f32,
    /// `None` : pas de chaleur mortelle (cactus).
    pub chaleur: Option<f32>,
    /// Biomes où la culture pousse 25 % plus vite (fragments de nom).
    pub favorables: &'static [&'static str],
    /// Culture issue des caves : n'a pas besoin du ciel.
    pub cave: bool,
    /// Culture de terre labourée : seule à craindre la sécheresse sans irrigation (l'irrigation
    /// se lit sur l'humidité de la terre labourée).
    pub terre_labouree: bool,
    /// Vitesse propre de la culture, 1 pour la plupart (l'orge : 1,2, revue du lot D).
    pub facteur: f32,
}

const fn p(
    ob: f32,
    oh: f32,
    ab: f32,
    ah: f32,
    gel: f32,
    chaleur: f32,
    favorables: &'static [&'static str],
) -> Plage {
    Plage {
        optimum_bas: ob,
        optimum_haut: oh,
        arret_bas: ab,
        arret_haut: ah,
        gel,
        chaleur: Some(chaleur),
        favorables,
        cave: false,
        terre_labouree: true,
        facteur: 1.0,
    }
}

/// Culture qui ne pousse pas sur terre labourée (tronc, terre, sable) : pas de sécheresse.
const fn hors_champ(pl: Plage) -> Plage {
    Plage {
        terre_labouree: false,
        ..pl
    }
}

/// Plage d'une culture d'après son bloc. `None` : le bloc n'est pas une culture suivie.
pub fn plage(bloc: &str) -> Option<Plage> {
    Some(match bloc {
        // Chaleur mortelle 46 °C (38 avant) : décision de Kolann du 16/12/2026, « Élargir le blé ».
        // Il passe l'été de la savane à ×1,2, vague moyenne comprise (44 °C), avec 2 °C de marge ;
        // il meurt toujours l'après-midi d'été du désert, et dans les badlands sous une vague.
        "minecraft:wheat" => p(12.0, 24.0, 4.0, 32.0, -6.0, 46.0, &["plains", "forest"]),
        // Orge et seigle, rustiques (lot D, arbitrage de la revue) : le seigle tient jusqu'à -15 °C,
        // l'orge pousse 20 % plus vite.
        "realistic_survival:barley" => Plage { facteur: 1.2, ..p(6.0, 20.0, 0.0, 28.0, -12.0, 34.0, FROIDS) },
        "realistic_survival:rye" => p(6.0, 20.0, 0.0, 28.0, -15.0, 34.0, FROIDS),
        "minecraft:carrots" => p(10.0, 22.0, 3.0, 30.0, -5.0, 36.0, &["plains", "taiga"]),
        "minecraft:potatoes" => p(12.0, 22.0, 6.0, 28.0, -1.0, 34.0, &["plains", "taiga"]),
        "minecraft:beetroots" => p(8.0, 22.0, 2.0, 30.0, -4.0, 36.0, &["plains", "forest"]),
        "minecraft:pumpkin_stem" | "minecraft:attached_pumpkin_stem" => {
            p(18.0, 30.0, 10.0, 36.0, 1.0, 40.0, &["plains", "forest"])
        }
        "minecraft:melon_stem" | "minecraft:attached_melon_stem" => {
            p(22.0, 34.0, 14.0, 40.0, 2.0, 44.0, &["jungle", "savanna"])
        }
        "minecraft:cocoa" => hors_champ(p(22.0, 32.0, 16.0, 38.0, 8.0, 42.0, &["jungle"])),
        "minecraft:sugar_cane" => hors_champ(p(
            20.0,
            34.0,
            12.0,
            40.0,
            0.0,
            44.0,
            &["swamp", "jungle", "beach"],
        )),
        "minecraft:sweet_berry_bush" => {
            hors_champ(p(6.0, 20.0, -2.0, 28.0, -20.0, 34.0, &["taiga"]))
        }
        "realistic_survival:flax" => p(10.0, 24.0, 4.0, 30.0, -4.0, 36.0, &["plains"]),
        "minecraft:cactus" => Plage {
            chaleur: None,
            terre_labouree: false,
            ..p(20.0, 45.0, 8.0, 52.0, -2.0, 0.0, &["desert", "badlands"])
        },
        // Cultures des caves et du Nether : jamais limitées par le ciel, pousse vanilla.
        "minecraft:brown_mushroom"
        | "minecraft:red_mushroom"
        | "minecraft:cave_vines"
        | "minecraft:cave_vines_plant"
        | "minecraft:big_dripleaf"
        | "minecraft:small_dripleaf"
        | "minecraft:azalea"
        | "minecraft:moss_block"
        | "minecraft:nether_wart" => Plage {
            cave: true,
            chaleur: None,
            terre_labouree: false,
            ..p(-50.0, 80.0, -60.0, 90.0, -100.0, 0.0, &[])
        },
        _ => return None,
    })
}

/// Biomes favorables à l'orge et au seigle : taïgas, sommets et pentes, prairie d'altitude, bosquet
/// enneigé, collines venteuses (le « montagne » du cahier).
/// (« :grove » : le bosquet enneigé, pas la cerisaie.)
const FROIDS: &[&str] = &["taiga", "peaks", "slopes", "meadow", ":grove", "windswept"];

/// Vitesse de pousse de 0 à 1,25 : celle de vanilla dans l'optimum, en ligne droite vers 0 jusqu'à
/// l'arrêt, +25 % dans un biome favorable, fois la vitesse propre de la culture.
pub fn vitesse(pl: &Plage, t: f32, biome: &str) -> f32 {
    let base = if t < pl.arret_bas || t > pl.arret_haut {
        0.0
    } else if t < pl.optimum_bas {
        (t - pl.arret_bas) / (pl.optimum_bas - pl.arret_bas)
    } else if t > pl.optimum_haut {
        (pl.arret_haut - t) / (pl.arret_haut - pl.optimum_haut)
    } else {
        1.0
    };
    let favorable = pl.favorables.iter().any(|f| biome.contains(f));
    base * if favorable { 1.25 } else { 1.0 } * pl.facteur
}

/// Degrés gagnés contre le gel par le paillage.
pub const PROTECTION_PAILLAGE: f32 = 3.0;
/// Degrés gagnés contre le gel par le voile d'hivernage.
pub const PROTECTION_VOILE: f32 = 4.0;
/// Le voile d'hivernage prend de la lumière : 20 % de pousse en moins.
pub const PERTE_POUSSE_VOILE: f32 = 0.2;
/// Degrés gagnés contre la chaleur sous une ombrière.
pub const PROTECTION_OMBRIERE: f32 = 5.0;
/// Une ombrière protège les cultures jusqu'à 3 blocs sous elle.
pub const HAUTEUR_OMBRIERE: i32 = 3;
/// Un biome est froid si sa moyenne annuelle est sous 8 °C (taïgas, plaines enneigées) : son herbe
/// donne des graines d'orge et de seigle. 8 °C pile (cerisaie, grotte luxuriante, rivière) n'en est
/// pas (revue F5).
pub const SEUIL_BIOME_FROID: f32 = 8.0;
/// Biomes froids nommément, quelle que soit leur moyenne : prairie d'altitude, bosquet enneigé,
/// collines venteuses (le « montagne » du cahier, revue F10).
/// Le nom entier, ou son début s'il finit par `_` (`windswept_hills`, `windswept_forest`…).
pub const BIOMES_FROIDS_NOMMES: [&str; 3] = ["meadow", "grove", "windswept_"];
/// Une culture mûre meurt une fois sur quatre aux tics où il fait plus froid que son gel (ou plus
/// chaud que sa chaleur) ; au-dessus de son gel, de 2 °C au plus, les joueurs proches sont prévenus.
pub const ALERTE_GEL: f32 = 2.0;
/// Hors de sa plage (gel, chaleur), une culture recule une fois sur quatre et s'arrête sinon.
pub const CHANCE_RECUL: f32 = 0.25;

/// Ce qui protège ou expose la culture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// Eau à 4 blocs (terre hydratée).
    pub irriguee: bool,
    /// Paillage : +3 °C contre le gel, sécheresse annulée.
    pub paillage: bool,
    /// Voile d'hivernage : +4 °C contre le gel, 20 % de pousse en moins.
    pub voile: bool,
    /// Ombrière au-dessus : -5 °C contre la chaleur.
    pub ombriere: bool,
    /// Jours passés sans lumière du ciel.
    pub jours_sans_ciel: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Rien à faire : la pousse suit sa vitesse.
    Pousse,
    /// La culture ne pousse pas cette fois.
    Arret,
    /// Elle perd un stade (au stade 0, elle meurt).
    Recule,
    /// Elle meurt.
    Meurt,
}

/// La température que la culture ressent : sous une ombrière, 5 °C de moins quand il fait plus
/// chaud que son optimum, sans descendre sous l'optimum (l'ombre ne fait pas geler).
pub fn temperature_vue(pl: &Plage, t: f32, s: &Situation) -> f32 {
    if s.ombriere && t > pl.optimum_haut {
        (t - PROTECTION_OMBRIERE).max(pl.optimum_haut)
    } else {
        t
    }
}

/// La vitesse de pousse là où est la culture : sa température vue, et 20 % de moins sous un voile.
pub fn vitesse_situee(pl: &Plage, t: f32, biome: &str, s: &Situation) -> f32 {
    let v = vitesse(pl, temperature_vue(pl, t, s), biome);
    if s.voile { v * (1.0 - PERTE_POUSSE_VOILE) } else { v }
}

/// Un biome de cette moyenne annuelle est-il froid (graines d'orge et de seigle dans son herbe) ?
pub fn biome_froid(moyenne_annuelle: f32) -> bool {
    moyenne_annuelle < SEUIL_BIOME_FROID
}

/// Comment juger un biome pour les graines d'orge et de seigle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiomeDesGraines {
    Froid,
    PasFroid,
    /// Une rivière prend la température des terres voisines : à relire autour.
    CommeSesVoisins,
}

/// Le biome `id` (identifiant complet) de moyenne annuelle `moyenne` : froid, pas froid, ou à juger
/// par ses voisins (rivière). Les grottes ne sont jamais froides : leur herbe n'est pas un pré.
pub fn biome_des_graines(id: &str, moyenne: f32) -> BiomeDesGraines {
    let chemin = id.rsplit(':').next().unwrap_or(id);
    if chemin.contains("cave") || chemin == "deep_dark" {
        BiomeDesGraines::PasFroid
    } else if chemin.contains("river") {
        BiomeDesGraines::CommeSesVoisins
    } else if biome_froid(moyenne) || BIOMES_FROIDS_NOMMES.iter().any(|n| chemin == *n || (n.ends_with('_') && chemin.starts_with(n))) {
        BiomeDesGraines::Froid
    } else {
        BiomeDesGraines::PasFroid
    }
}

/// Pourquoi une culture souffre : ce que dira le message de sa mort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Gel,
    Chaleur,
    Secheresse,
    Ombre,
}

impl Cause {
    pub fn code(self) -> &'static str {
        match self {
            Cause::Gel => "gel",
            Cause::Chaleur => "chaleur",
            Cause::Secheresse => "secheresse",
            Cause::Ombre => "ombre",
        }
    }
}

/// Le seuil de gel d'une culture avec ses protections (paillage, voile).
pub fn gel_protege(pl: &Plage, s: &Situation) -> f32 {
    pl.gel - if s.paillage { PROTECTION_PAILLAGE } else { 0.0 } - if s.voile { PROTECTION_VOILE } else { 0.0 }
}

/// Le seuil de chaleur d'une culture, irrigation comprise (`None` : pas de chaleur mortelle).
pub fn chaleur_mortelle(pl: &Plage, s: &Situation) -> Option<f32> {
    pl.chaleur.map(|c| c + if s.irriguee { 5.0 } else { 0.0 })
}

/// Ce qui fait souffrir la culture à `t`, dans l'ordre du verdict : cave, gel, chaleur, sécheresse.
pub fn cause(pl: &Plage, t: f32, s: &Situation) -> Option<Cause> {
    if !pl.cave && s.jours_sans_ciel >= 3.0 {
        return Some(Cause::Ombre);
    }
    if t < gel_protege(pl, s) {
        return Some(Cause::Gel);
    }
    let t = temperature_vue(pl, t, s);
    if chaleur_mortelle(pl, s).is_some_and(|c| t > c) {
        return Some(Cause::Chaleur);
    }
    if pl.terre_labouree && t > 30.0 && !s.irriguee && !s.paillage {
        return Some(Cause::Secheresse);
    }
    None
}

/// Le sort d'une culture mûre à un tic aléatoire (revue F3, E2) : elle ne recule plus ; sous son gel
/// ou au-dessus de sa chaleur, elle meurt une fois sur quatre. Ni la cave ni la sécheresse ne la
/// tuent : le grain est fait.
pub fn mure_meurt(pl: &Plage, t: f32, s: &Situation, tirage: f32) -> Option<Cause> {
    match cause(pl, t, s) {
        Some(c @ (Cause::Gel | Cause::Chaleur)) if tirage < CHANCE_RECUL => Some(c),
        _ => None,
    }
}

/// Le gel menace-t-il une culture mûre (à 2 °C de son seuil, protections comprises) ?
pub fn gel_menace(pl: &Plage, t: f32, s: &Situation) -> bool {
    t < gel_protege(pl, s) + ALERTE_GEL
}

/// La poudre d'os fait-elle pousser cette culture (revue F2) ? Seulement si elle pourrait pousser
/// d'elle-même : ni gel, ni chaleur, ni cave, et une vitesse non nulle là où elle est.
pub fn poudre_d_os_permise(pl: &Plage, t: f32, biome: &str, s: &Situation) -> bool {
    !matches!(cause(pl, t, s), Some(Cause::Gel | Cause::Chaleur | Cause::Ombre)) && vitesse_situee(pl, t, biome, s) > 0.0
}

/// Décide du sort d'une culture à un tic aléatoire. `tirage` est un nombre de 0 à 1.
pub fn verdict(pl: &Plage, t: f32, s: &Situation, tirage: f32) -> Verdict {
    if !pl.cave {
        // Sans ciel : 3 jours de pousse (réserves de la graine), puis arrêt, mort à 7 jours.
        if s.jours_sans_ciel >= 7.0 {
            return Verdict::Meurt;
        }
        if s.jours_sans_ciel >= 3.0 {
            return Verdict::Arret;
        }
    }
    // Gel et chaleur (sous l'ombrière) : les seuils de `cause`, une seule écriture (revue F9).
    match cause(pl, t, s) {
        Some(Cause::Gel | Cause::Chaleur) => {
            return if tirage < CHANCE_RECUL { Verdict::Recule } else { Verdict::Arret };
        }
        Some(Cause::Secheresse) if tirage < 0.10 => return Verdict::Recule,
        _ => {}
    }
    Verdict::Pousse
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_ble_pousse_au_printemps_et_s_arrete_au_froid() {
        let ble = plage("minecraft:wheat").unwrap();
        assert_eq!(vitesse(&ble, 18.0, "minecraft:desert"), 1.0);
        assert_eq!(vitesse(&ble, 18.0, "minecraft:plains"), 1.25);
        assert_eq!(vitesse(&ble, 8.0, "x"), 0.5);
        assert_eq!(vitesse(&ble, 2.0, "x"), 0.0);
    }

    #[test]
    fn le_gel_fait_reculer_une_fois_sur_quatre() {
        let ble = plage("minecraft:wheat").unwrap();
        let s = Situation::default();
        assert_eq!(verdict(&ble, -8.0, &s, 0.1), Verdict::Recule);
        assert_eq!(verdict(&ble, -8.0, &s, 0.5), Verdict::Arret);
        let voile = Situation { voile: true, ..s };
        assert_eq!(verdict(&ble, -8.0, &voile, 0.1), Verdict::Pousse);
    }

    #[test]
    fn l_irrigation_repousse_la_chaleur() {
        let ble = plage("minecraft:wheat").unwrap();
        let irriguee = Situation {
            irriguee: true,
            ..Default::default()
        };
        let chaud = ble.chaleur.unwrap() + 2.0;
        assert_eq!(
            verdict(&ble, chaud, &Situation::default(), 0.1),
            Verdict::Recule
        );
        assert_eq!(verdict(&ble, chaud, &irriguee, 0.1), Verdict::Pousse);
    }

    #[test]
    fn la_cave_tue_ce_qui_n_en_vient_pas() {
        let ble = plage("minecraft:wheat").unwrap();
        let champignon = plage("minecraft:red_mushroom").unwrap();
        let cave = Situation {
            jours_sans_ciel: 8.0,
            irriguee: true,
            ..Default::default()
        };
        assert_eq!(
            verdict(
                &ble,
                15.0,
                &Situation {
                    jours_sans_ciel: 2.0,
                    irriguee: true,
                    ..Default::default()
                },
                0.9
            ),
            Verdict::Pousse
        );
        assert_eq!(
            verdict(
                &ble,
                15.0,
                &Situation {
                    jours_sans_ciel: 4.0,
                    ..Default::default()
                },
                0.9
            ),
            Verdict::Arret
        );
        assert_eq!(verdict(&ble, 15.0, &cave, 0.9), Verdict::Meurt);
        assert_eq!(verdict(&champignon, 12.0, &cave, 0.9), Verdict::Pousse);
    }

    #[test]
    fn la_secheresse_ne_touche_que_la_terre_labouree() {
        let sec = Situation::default();
        for bloc in ["minecraft:cocoa", "minecraft:sweet_berry_bush", "minecraft:cactus"] {
            let pl = plage(bloc).unwrap();
            assert!(!pl.terre_labouree, "{bloc}");
            assert_eq!(verdict(&pl, 31.0, &sec, 0.05), Verdict::Pousse, "{bloc}");
        }
        let ble = plage("minecraft:wheat").unwrap();
        assert!(ble.terre_labouree);
        assert_eq!(verdict(&ble, 31.0, &sec, 0.05), Verdict::Recule);
    }

    #[test]
    fn orge_et_seigle_sont_rustiques() {
        for bloc in ["realistic_survival:barley", "realistic_survival:rye"] {
            let pl = plage(bloc).unwrap();
            assert!(pl.terre_labouree && !pl.cave, "{bloc}");
            // pousse pleine de 6 à 20 °C, plus vite en taïga
            assert_eq!(vitesse(&pl, 6.0, "minecraft:plains"), pl.facteur);
            assert_eq!(vitesse(&pl, 20.0, "minecraft:plains"), pl.facteur);
            assert_eq!(vitesse(&pl, 12.0, "minecraft:snowy_taiga"), 1.25 * pl.facteur);
            // -10 °C : le blé recule, l'orge et le seigle tiennent
            let ble = plage("minecraft:wheat").unwrap();
            let s = Situation::default();
            assert_eq!(verdict(&ble, -10.0, &s, 0.1), Verdict::Recule);
            assert_eq!(verdict(&pl, -10.0, &s, 0.1), Verdict::Pousse);
            assert_eq!(verdict(&pl, pl.gel - 1.0, &s, 0.1), Verdict::Recule);
        }
        // le seigle tient jusqu'à -15 °C, l'orge pousse 20 % plus vite
        let (orge, seigle) = (plage("realistic_survival:barley").unwrap(), plage("realistic_survival:rye").unwrap());
        assert_eq!((orge.gel, seigle.gel), (-12.0, -15.0));
        assert!((vitesse(&orge, 12.0, "x") - 1.2).abs() < 1e-6 && vitesse(&seigle, 12.0, "x") == 1.0);
        for b in ["minecraft:meadow", "minecraft:grove", "minecraft:windswept_hills", "minecraft:taiga"] {
            assert!(vitesse(&seigle, 12.0, b) > 1.0, "{b}");
        }
    }

    #[test]
    fn une_culture_mure_ne_recule_pas_elle_meurt_sous_son_gel() {
        let ble = plage("minecraft:wheat").unwrap();
        let s = Situation::default();
        assert_eq!(mure_meurt(&ble, ble.gel - 0.5, &s, 0.1), Some(Cause::Gel));
        assert_eq!(mure_meurt(&ble, ble.gel - 0.5, &s, 0.3), None);
        assert_eq!(mure_meurt(&ble, ble.gel + 0.5, &s, 0.0), None);
        assert_eq!(mure_meurt(&ble, ble.chaleur.unwrap() + 1.0, &s, 0.1), Some(Cause::Chaleur));
        // ni la sécheresse ni la cave ne tuent un grain fait
        assert_eq!(mure_meurt(&ble, 31.0, &s, 0.0), None);
        assert_eq!(mure_meurt(&ble, 15.0, &Situation { jours_sans_ciel: 9.0, ..s }, 0.0), None);
        // protégée, elle tient plus bas ; l'alerte part 2 °C avant le seuil
        let couverte = Situation { paillage: true, voile: true, ..s };
        assert_eq!(gel_protege(&ble, &couverte), ble.gel - PROTECTION_PAILLAGE - PROTECTION_VOILE);
        assert_eq!(mure_meurt(&ble, ble.gel - 5.0, &couverte, 0.0), None);
        assert!(gel_menace(&ble, ble.gel + 1.5, &s) && !gel_menace(&ble, ble.gel + 2.5, &s));
    }

    #[test]
    fn la_cause_suit_l_ordre_du_verdict() {
        let ble = plage("minecraft:wheat").unwrap();
        let s = Situation::default();
        assert_eq!(cause(&ble, ble.gel - 1.0, &s), Some(Cause::Gel));
        assert_eq!(cause(&ble, ble.chaleur.unwrap() + 2.0, &s), Some(Cause::Chaleur));
        assert_eq!(cause(&ble, 31.0, &s), Some(Cause::Secheresse));
        assert_eq!(cause(&ble, 31.0, &Situation { paillage: true, ..s }), None);
        assert_eq!(cause(&ble, 15.0, &Situation { jours_sans_ciel: 3.0, ..s }), Some(Cause::Ombre));
        assert_eq!(cause(&ble, 15.0, &s), None);
        // chaque Recule ou Meurt du verdict a sa cause
        for t in [-30.0, -7.0, 0.0, 15.0, 31.0, 36.0, 45.0] {
            for j in [0.0, 4.0, 8.0] {
                let si = Situation { jours_sans_ciel: j, ..s };
                if matches!(verdict(&ble, t, &si, 0.0), Verdict::Recule | Verdict::Meurt) {
                    assert!(cause(&ble, t, &si).is_some(), "{t} {j}");
                }
            }
        }
    }

    #[test]
    fn la_poudre_d_os_ne_force_ni_le_gel_ni_la_chaleur_ni_la_cave() {
        let ble = plage("minecraft:wheat").unwrap();
        let s = Situation::default();
        assert!(poudre_d_os_permise(&ble, 18.0, "minecraft:plains", &s));
        assert!(!poudre_d_os_permise(&ble, -20.0, "minecraft:plains", &s));
        assert!(!poudre_d_os_permise(&ble, 2.0, "minecraft:plains", &s)); // trop froid pour pousser
        assert!(!poudre_d_os_permise(&ble, 45.0, "minecraft:plains", &s));
        assert!(!poudre_d_os_permise(&ble, 18.0, "minecraft:plains", &Situation { jours_sans_ciel: 8.0, ..s }));
        // la sécheresse ralentit sans interdire
        assert!(poudre_d_os_permise(&ble, 30.5, "minecraft:plains", &s));
    }

    #[test]
    fn le_paillage_repousse_le_gel_de_trois_degres_et_annule_la_secheresse() {
        let ble = plage("minecraft:wheat").unwrap();
        let paille = Situation { paillage: true, ..Default::default() };
        // gel du blé à -6 : -8 le tue sans paillage, pas avec ; -10 le tue malgré le paillage
        assert_eq!(verdict(&ble, -8.0, &Situation::default(), 0.1), Verdict::Recule);
        assert_eq!(verdict(&ble, -8.0, &paille, 0.1), Verdict::Pousse);
        assert_eq!(verdict(&ble, -10.0, &paille, 0.1), Verdict::Recule);
        // terre sèche à 31 °C : le paillage garde l'humidité
        assert_eq!(verdict(&ble, 31.0, &paille, 0.05), Verdict::Pousse);
        // voile et paillage s'ajoutent : +7 °C
        let les_deux = Situation { paillage: true, voile: true, ..Default::default() };
        assert_eq!(verdict(&ble, -12.9, &les_deux, 0.1), Verdict::Pousse);
        assert_eq!(verdict(&ble, -13.1, &les_deux, 0.1), Verdict::Recule);
    }

    #[test]
    fn le_voile_prend_vingt_pour_cent_de_pousse() {
        let ble = plage("minecraft:wheat").unwrap();
        let voile = Situation { voile: true, ..Default::default() };
        assert_eq!(vitesse_situee(&ble, 18.0, "x", &Situation::default()), 1.0);
        assert!((vitesse_situee(&ble, 18.0, "x", &voile) - 0.8).abs() < 1e-6);
        assert!((vitesse_situee(&ble, 18.0, "minecraft:plains", &voile) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn l_ombriere_retire_cinq_degres_contre_la_chaleur_seulement() {
        let ble = plage("minecraft:wheat").unwrap();
        let ombre = Situation { ombriere: true, ..Default::default() };
        // 3 °C au-dessus de la chaleur mortelle du blé tue sans ombre, pas dessous ; 6 tue encore
        let c = ble.chaleur.unwrap();
        assert_eq!(verdict(&ble, c + 3.0, &Situation::default(), 0.1), Verdict::Recule);
        assert_eq!(verdict(&ble, c + 3.0, &ombre, 0.5), Verdict::Pousse);
        assert_eq!(verdict(&ble, c + 6.0, &ombre, 0.1), Verdict::Recule);
        // pousse : 28 °C ressentis comme 24, l'optimum ; jamais plus froid que l'optimum
        assert_eq!(temperature_vue(&ble, 28.0, &ombre), 24.0);
        assert_eq!(temperature_vue(&ble, 26.0, &ombre), 24.0);
        assert_eq!(temperature_vue(&ble, 10.0, &ombre), 10.0);
        assert_eq!(vitesse_situee(&ble, 28.0, "x", &ombre), 1.0);
        assert!(vitesse_situee(&ble, 28.0, "x", &Situation::default()) < 1.0);
        // le gel n'est pas touché
        assert_eq!(verdict(&ble, -8.0, &ombre, 0.1), Verdict::Recule);
        // la sécheresse au-dessus de 30 °C se juge à l'ombre
        assert_eq!(verdict(&ble, 33.0, &ombre, 0.05), Verdict::Pousse);
    }

    #[test]
    fn biomes_froids() {
        assert!(biome_froid(4.0)); // taïga
        assert!(!biome_froid(8.0)); // 8 °C pile : pas froid
        assert!(biome_froid(-12.0));
        assert!(!biome_froid(12.5)); // plaine
        assert!(!biome_froid(f32::NAN));
        use BiomeDesGraines::*;
        assert_eq!(biome_des_graines("minecraft:meadow", 8.0), Froid);
        assert_eq!(biome_des_graines("minecraft:grove", 8.0), Froid);
        assert_eq!(biome_des_graines("minecraft:windswept_hills", 9.0), Froid);
        assert_eq!(biome_des_graines("minecraft:cherry_grove", 8.0), PasFroid);
        assert_eq!(biome_des_graines("minecraft:lush_caves", 8.0), PasFroid);
        assert_eq!(biome_des_graines("minecraft:dripstone_caves", 2.0), PasFroid);
        assert_eq!(biome_des_graines("minecraft:river", 8.0), CommeSesVoisins);
        assert_eq!(biome_des_graines("minecraft:frozen_river", -5.0), CommeSesVoisins);
        assert_eq!(biome_des_graines("minecraft:snowy_plains", -2.0), Froid);
        assert_eq!(biome_des_graines("minecraft:plains", 12.5), PasFroid);
    }
    /// Décision de Kolann du 16/12/2026, « Élargir le blé » : l'après-midi d'été le plus chaud, vague
    /// moyenne comprise (+7 °C, moitié sous la chaleur tropicale), calculé comme pour les bêtes
    /// (`elevage`, plages élargies).
    #[test]
    fn le_ble_passe_l_ete_de_la_savane_mais_pas_celui_du_desert() {
        use crate::domaine::climat::{PART_VAGUE_TROPIQUES, Profil, RAYONNEMENT_NOCTURNE};
        use crate::domaine::reglages::Reglages;
        use crate::domaine::saisons::famille_du_biome;
        let apres_midi = |biome: &str, k: f32, vague: f32| {
            let r = Reglages { amplitude_saisons: Some(k), amplitude_jour_nuit: Some(k), ..Reglages::default() };
            let p = Profil::du_biome(biome, 2.0, 0.0, 2.0, &r);
            let part = if famille_du_biome(biome, 2.0).chaleur_tropicale() { PART_VAGUE_TROPIQUES } else { 1.0 };
            let surplus = (p.rayonnement - RAYONNEMENT_NOCTURNE) / std::f32::consts::PI;
            let ete = p.saisons.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            p.moyenne + ete + p.amplitude + surplus + vague * part
        };
        let ble = plage("minecraft:wheat").unwrap();
        let chaleur = ble.chaleur.unwrap();
        for savane in ["minecraft:savanna", "minecraft:savanna_plateau", "minecraft:windswept_savanna"] {
            let t = apres_midi(savane, 1.2, 7.0);
            assert!(t + 1.9 <= chaleur, "{savane} : {t:.1} °C contre {chaleur} °C");
        }
        assert!(apres_midi("minecraft:desert", 1.2, 0.0) > chaleur, "le désert reste mortel");
        assert!(apres_midi("minecraft:badlands", 1.2, 7.0) > chaleur, "les badlands, sous une vague");
        // Le confort et l'arrêt restent sous la chaleur mortelle.
        assert!(ble.optimum_haut < ble.arret_haut && ble.arret_haut < chaleur);
    }
}
