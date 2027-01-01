//! Calendrier des saisons et décalage de température par famille de climat (§7.1 et §7.2).

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saison {
    Printemps,
    Ete,
    Automne,
    Hiver,
}

impl Saison {
    pub fn nom(self) -> &'static str {
        match self {
            Saison::Printemps => "printemps",
            Saison::Ete => "été",
            Saison::Automne => "automne",
            Saison::Hiver => "hiver",
        }
    }

    /// Le nom précédé de « de » accordé : « du printemps », « de l'été ».
    pub fn complement(self) -> &'static str {
        match self {
            Saison::Printemps => "du printemps",
            Saison::Ete => "de l'été",
            Saison::Automne => "de l'automne",
            Saison::Hiver => "de l'hiver",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    fn depuis_index(i: u32) -> Saison {
        match i % 4 {
            0 => Saison::Printemps,
            1 => Saison::Ete,
            2 => Saison::Automne,
            _ => Saison::Hiver,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Debut,
    Coeur,
    Fin,
}

impl Phase {
    pub fn nom(self) -> &'static str {
        match self {
            Phase::Debut => "début",
            Phase::Coeur => "cœur",
            Phase::Fin => "fin",
        }
    }
}

impl Date {
    /// « fin de l'été », « début du printemps ».
    pub fn libelle(&self) -> String {
        format!("{} {}", self.phase.nom(), self.saison.complement())
    }
}

/// Date retenue par les règles : la vraie, ou une fin de printemps fixe quand le module Saisons est
/// coupé (conception §1.5). Seul point où cette règle est écrite.
pub fn date_effective(
    jour: i64,
    fraction: f32,
    jours_par_saison: u32,
    saisons_actives: bool,
) -> Date {
    if saisons_actives {
        date(jour, fraction, jours_par_saison)
    } else {
        // L'avant-dernier jour du printemps, ou le dernier s'il n'est pas encore dans la fin ;
        // jamais au-delà du printemps, même avec une saison d'un ou deux jours.
        let jps = jours_par_saison.clamp(1, 10_000) as i64;
        let avant_dernier = (jps - 2).max(0);
        let fixe = if avant_dernier * 3 / jps >= 2 {
            avant_dernier
        } else {
            jps - 1
        };
        date(fixe, fraction, jours_par_saison)
    }
}

/// Une date du calendrier du mod.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Date {
    /// Jour du monde (0 au premier jour).
    pub jour: i64,
    pub annee: i64,
    pub saison: Saison,
    pub phase: Phase,
    /// Jour dans la saison, à partir de 0.
    pub jour_saison: u32,
    pub jours_par_saison: u32,
    /// Position dans l'année, de 0 (premier jour du printemps) à 1, fraction du jour comprise.
    pub position: f32,
}

/// Date du jour `jour` du monde ; `fraction` est l'avancée dans la journée (0 à 1).
pub fn date(jour: i64, fraction: f32, jours_par_saison: u32) -> Date {
    // Bornée : `jour_saison * 3` ne peut pas déborder, même avec un réglage absurde.
    let jps = jours_par_saison.clamp(1, 10_000);
    let longueur = jps as i64 * 4;
    let jour_annee = jour.rem_euclid(longueur);
    let annee = jour.div_euclid(longueur);
    let saison = Saison::depuis_index((jour_annee / jps as i64) as u32);
    let jour_saison = (jour_annee % jps as i64) as u32;
    let tiers = jour_saison * 3 / jps;
    let phase = match tiers {
        0 => Phase::Debut,
        1 => Phase::Coeur,
        _ => Phase::Fin,
    };
    let position =
        ((jour_annee as f32 + fraction.clamp(0.0, 1.0)) / longueur as f32).rem_euclid(1.0);
    Date {
        jour,
        annee,
        saison,
        phase,
        jour_saison,
        jours_par_saison: jps,
        position,
    }
}

/// Interpole une valeur donnée au cœur de chaque saison (printemps, été, automne, hiver),
/// en douceur sur toute l'année : jamais de saut d'un jour à l'autre.
pub fn interpoler_annee(position: f32, coeurs: [f32; 4]) -> f32 {
    // Le cœur de la saison i est au milieu de son quart d'année.
    let p = position.rem_euclid(1.0) * 4.0 - 0.5;
    let p = p.rem_euclid(4.0);
    let i = p.floor() as usize % 4;
    let suivant = (i + 1) % 4;
    let t = p - p.floor();
    let lisse = (1.0 - (t * PI).cos()) / 2.0;
    coeurs[i] + (coeurs[suivant] - coeurs[i]) * lisse
}

/// Famille de climat, déduite du biome (§7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Famille {
    Temperee,
    Froide,
    Aride,
    /// Jungle, bambouseraie, mangrove : chaleur tropicale, averse de 18 h et mousson (§7.6).
    Tropicale,
    Ocean,
    Nether,
    End,
    /// Savane : la chaleur des tropiques, sans pluie ni neige, comme le désert (décision de Kolann
    /// du 16/12/2026 : « on oublie la pluie en savane c'est un endroit sec aussi »). Dernière de la
    /// liste : son code dans l'état du joueur (`as u8`) est 7, ceux des autres ne bougent pas.
    Savane,
}

/// Déduit la famille à partir de l'identifiant du biome et de sa température vanilla.
pub fn famille_du_biome(id: &str, t_vanilla: f32) -> Famille {
    let nom = id.rsplit(':').next().unwrap_or(id);
    if id.contains("nether")
        || matches!(
            nom,
            "crimson_forest" | "warped_forest" | "soul_sand_valley" | "basalt_deltas"
        )
    {
        return Famille::Nether;
    }
    if nom.contains("end")
        && (nom.starts_with("end")
            || nom.contains("_end")
            || nom == "the_end"
            || nom == "small_end_islands")
    {
        return Famille::End;
    }
    // Un nom qui finit par « ocean » : un « oceanside_meadow » de mod reste une terre.
    if nom.ends_with("ocean") || nom == "river" || nom == "beach" {
        return Famille::Ocean;
    }
    if nom.contains("savanna") {
        return Famille::Savane;
    }
    if nom.contains("jungle")
        || nom.contains("mangrove")
        || nom == "bamboo_jungle"
    {
        return Famille::Tropicale;
    }
    if nom.contains("desert") || nom.contains("badlands") {
        return Famille::Aride;
    }
    if t_vanilla <= 0.3 {
        return Famille::Froide;
    }
    Famille::Temperee
}

impl Famille {
    /// Sans pluie ni neige quand le module Météo est allumé : désert, badlands, savane.
    pub fn seche(self) -> bool {
        matches!(self, Famille::Aride | Famille::Savane)
    }

    /// La chaleur des tropiques (saisons de ±2 °C, vagues pour moitié) : jungle, mangrove, savane.
    pub fn chaleur_tropicale(self) -> bool {
        matches!(self, Famille::Tropicale | Famille::Savane)
    }
}

/// Le cœur de l'hiver tempéré doux (`[climat] hiver_tempere = "doux"`, revue E9) : les normales du
/// centre de la France, janvier 4,5 pour 11,5 de moyenne.
pub const HIVER_TEMPERE_DOUX: f32 = -7.0;

/// `coeurs_saison`, l'hiver tempéré réglé (`hiver_doux`) : la seule lecture du réglage.
pub fn coeurs_saison_regles(famille: Famille, hiver_doux: bool) -> [f32; 4] {
    let mut c = coeurs_saison(famille);
    if hiver_doux && famille == Famille::Temperee {
        c[3] = HIVER_TEMPERE_DOUX;
    }
    c
}

/// Écart à la moyenne annuelle au cœur du printemps (avril), de l'été (juillet), de l'automne
/// (octobre) et de l'hiver (janvier), d'après les normales 1991-2020.
pub fn coeurs_saison(famille: Famille) -> [f32; 4] {
    match famille {
        // Printemps, été et automne du centre de la France (avril 11, juillet 20, octobre 12,5 pour
        // 11,5 de moyenne) ; un hiver franc d'Europe centrale, janvier -0,5 (décisions de Kolann du
        // 16/12/2026 : neige en forêt tempérée, puis ramener l'été, seul l'hiver refroidit). La
        // moyenne de l'année baisse d'environ 1,2 °C. À ×1,2, les aubes du cœur de l'hiver sont vers
        // -9 °C en forêt et la neige y tient une vingtaine de jours par an, avec des redoux.
        Famille::Temperee => [-0.5, 8.0, 1.0, -12.0],
        // Taïga finlandaise : avril 3, juillet 15, octobre 3, janvier -10 pour 4 de moyenne.
        Famille::Froide => [-1.0, 11.0, -1.0, -14.0],
        // Sahara (In Salah) : janvier 13, juillet 35 ; l'après-midi d'été passe 40 °C.
        Famille::Aride => [0.0, 10.0, 1.0, -12.0],
        // Saison humide (été) et sèche (hiver), ±2 °C.
        Famille::Tropicale | Famille::Savane => [0.5, 2.0, 0.0, -2.0],
        // La mer tarde : plus douce en automne qu'au printemps.
        Famille::Ocean => [-1.5, 4.0, 2.0, -4.5],
        Famille::Nether | Famille::End => [0.0; 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_calendrier_compte_28_jours_par_saison() {
        assert_eq!(date(0, 0.0, 28).saison, Saison::Printemps);
        assert_eq!(date(27, 0.0, 28).saison, Saison::Printemps);
        assert_eq!(date(28, 0.0, 28).saison, Saison::Ete);
        assert_eq!(date(84, 0.0, 28).saison, Saison::Hiver);
        assert_eq!(date(112, 0.0, 28).saison, Saison::Printemps);
        assert_eq!(date(112, 0.0, 28).annee, 1);
        assert_eq!(date(10, 0.0, 28).phase, Phase::Coeur);
        assert_eq!(date(27, 0.0, 28).phase, Phase::Fin);
    }

    #[test]
    fn un_jour_negatif_reste_dans_l_annee() {
        let d = date(-1, 0.0, 28);
        assert_eq!(d.saison, Saison::Hiver);
        assert!((0.0..1.0).contains(&d.position));
    }

    /// L'écart de saison d'une famille aux normales (×1), comme le lit l'air (`climat::Profil` :
    /// `interpoler_annee` sur les cœurs). L'ancienne `delta_saison`, qui contournait le profil et son
    /// coefficient, est retirée (revue F9 du lot « amplitudes ») : seuls les tests la lisaient.
    fn delta_saison(famille: Famille, date: &Date) -> f32 {
        interpoler_annee(date.position, coeurs_saison(famille))
    }

    #[test]
    fn les_coeurs_de_saison_donnent_les_valeurs_du_tableau() {
        // Cœur de l'hiver : jour 98 sur 112.
        let hiver = date(98, 0.0, 28);
        assert!((delta_saison(Famille::Temperee, &hiver) + 12.0).abs() < 0.01);
        let ete = date(42, 0.0, 28);
        assert!((delta_saison(Famille::Temperee, &ete) - 8.0).abs() < 0.01);
    }

    #[test]
    fn le_changement_est_continu_d_un_jour_a_l_autre() {
        let mut avant = delta_saison(Famille::Froide, &date(0, 0.0, 28));
        for j in 1..224 {
            let v = delta_saison(Famille::Froide, &date(j, 0.0, 28));
            assert!((v - avant).abs() < 1.5, "saut au jour {j} : {avant} -> {v}");
            avant = v;
        }
    }

    #[test]
    fn les_familles_se_deduisent_du_biome() {
        assert_eq!(famille_du_biome("minecraft:plains", 0.8), Famille::Temperee);
        assert_eq!(
            famille_du_biome("minecraft:snowy_plains", 0.0),
            Famille::Froide
        );
        assert_eq!(famille_du_biome("minecraft:desert", 2.0), Famille::Aride);
        assert_eq!(
            famille_du_biome("minecraft:jungle", 0.95),
            Famille::Tropicale
        );
        for savane in ["minecraft:savanna", "minecraft:savanna_plateau", "minecraft:windswept_savanna"] {
            assert_eq!(famille_du_biome(savane, 2.0), Famille::Savane, "{savane}");
            assert!(Famille::Savane.seche() && Famille::Savane.chaleur_tropicale());
        }
        assert!(!Famille::Tropicale.seche() && Famille::Aride.seche());
        assert_eq!(
            famille_du_biome("minecraft:deep_ocean", 0.5),
            Famille::Ocean
        );
        assert_eq!(
            famille_du_biome("minecraft:nether_wastes", 2.0),
            Famille::Nether
        );
        assert_eq!(famille_du_biome("minecraft:the_end", 0.5), Famille::End);
        assert_eq!(
            famille_du_biome("minecraft:end_highlands", 0.5),
            Famille::End
        );
    }

    #[test]
    fn saisons_coupees_c_est_toujours_la_fin_du_printemps() {
        for jps in [1u32, 2, 3, 4, 5, 6, 28, 10_000] {
            let d = date_effective(123, 0.5, jps, false);
            assert_eq!(d.saison, Saison::Printemps, "jps {jps}");
            assert!(d.jour_saison < jps, "jps {jps}");
            if jps >= 3 {
                assert_eq!(d.phase, Phase::Fin, "jps {jps}");
            }
        }
        // Avec 28 jours, le jour retenu ne change pas.
        assert_eq!(date_effective(0, 0.0, 28, false).jour, 26);
    }
}
