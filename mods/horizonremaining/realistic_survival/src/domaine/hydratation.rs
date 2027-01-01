//! Soif (§9).

use super::corps::EtatCorps;
use super::maladie::{Provenance, SEUIL_MANQUE};

/// Jauge de soif, comme la faim : un niveau et une réserve cachée, de 0 à 20 chacun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soif {
    pub niveau: f32,
    pub reserve: f32,
}

impl Default for Soif {
    fn default() -> Self {
        Soif {
            niveau: 20.0,
            reserve: 5.0,
        }
    }
}

/// Ce qui fait boire davantage pendant la seconde écoulée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Besoins {
    pub t_res: f32,
    pub corps: EtatCorps,
    pub sprint: bool,
    pub minage: bool,
    /// Multiplicateur de la maladie de l'eau (1 : sain).
    pub maladie: f32,
}

/// Corps « chaud » : la soif vient 30 % plus vite.
pub const SOIF_CORPS_CHAUD: f32 = 1.3;
/// À ce niveau ou moins : lenteur.
pub const SEUIL_LENTEUR: f32 = 3.0;

/// Multiplicateur de consommation.
pub fn multiplicateur(b: &Besoins) -> f32 {
    let mut m = 1.0;
    if b.t_res > 32.0 {
        m *= 2.0;
    } else if b.t_res > 26.0 {
        m *= 1.5;
    }
    m *= match b.corps {
        EtatCorps::Chaud => SOIF_CORPS_CHAUD,
        EtatCorps::Hyperthermie | EtatCorps::CoupDeChaleur | EtatCorps::MortChaud => 2.0,
        _ => 1.0,
    };
    if b.sprint {
        m *= 2.0;
    } else if b.minage {
        m *= 1.3;
    }
    if b.maladie.is_finite() && b.maladie > 1.0 {
        m *= b.maladie;
    }
    m
}

/// Secondes par point de soif au repos et au frais, difficulté comprise (`tick_joueur` multiplie la
/// consommation par le facteur de la difficulté).
pub fn secondes_par_point_au_repos(secondes_par_point: f32, facteur_difficulte: f32) -> f32 {
    secondes_par_point.max(1.0) / facteur_difficulte.max(0.01)
}

/// Points d'eau montrés au joueur (0 à 20) : arrondis vers le haut, la rangée ne se vide qu'à 0.
/// Seule notation du niveau (HUD, carnet et `/survie`).
pub fn points(niveau: f32) -> i32 {
    if niveau.is_finite() { niveau.ceil().clamp(0.0, 20.0) as i32 } else { 20 }
}

/// Consomme pendant `dt` secondes ; `secondes_par_point` : 180 par défaut.
pub fn consommer(s: Soif, multiplicateur: f32, dt: f32, secondes_par_point: f32) -> Soif {
    let mut perte = multiplicateur * dt / secondes_par_point.max(1.0);
    let mut s = s;
    let depuis_reserve = perte.min(s.reserve);
    s.reserve -= depuis_reserve;
    perte -= depuis_reserve;
    s.niveau = (s.niveau - perte).max(0.0);
    s
}

/// Ce que donne une boisson ou un aliment juteux.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boisson {
    pub hydratation: f32,
    pub reserve: f32,
    /// Eau brute : sa provenance dit le risque de tomber malade.
    pub eau: Option<Provenance>,
    /// Effet sur la température du corps, en °C sur 60 s.
    pub chaleur: f32,
}

const fn b(hydratation: f32, reserve: f32) -> Boisson {
    Boisson {
        hydratation,
        reserve,
        eau: None,
        chaleur: 0.0,
    }
}

/// Une bouteille d'eau d'une provenance donnée.
pub fn eau(p: Provenance) -> Boisson {
    let reserve = match p {
        Provenance::Pure => 4.0,
        Provenance::Mer => 0.0,
        Provenance::Marais => 1.5,
        _ => 2.0,
    };
    let eau = (p.gravite() > 0.0).then_some(p);
    Boisson {
        eau,
        ..b(p.hydratation(), reserve)
    }
}

/// Boisson d'après l'objet consommé. `None` : l'objet ne désaltère pas.
pub fn boisson(id: &str) -> Option<Boisson> {
    Some(match id {
        // `minecraft:potion` n'est pas ici : seule une bouteille d'eau désaltère, et le jeu lit sa
        // provenance sur la bouteille avant de passer par `eau`. Une autre potion ne fait pas boire.
        "minecraft:milk_bucket" => b(4.0, 3.0),
        "minecraft:melon_slice" => b(2.0, 1.0),
        "minecraft:apple" | "minecraft:sweet_berries" | "minecraft:glow_berries" => b(1.0, 0.5),
        "minecraft:honey_bottle" => b(3.0, 1.0),
        "minecraft:mushroom_stew"
        | "minecraft:beetroot_soup"
        | "minecraft:rabbit_stew"
        | "minecraft:suspicious_stew" => b(4.0, 3.0),
        "minecraft:carrot" | "minecraft:beetroot" => b(1.0, 0.0),
        // Objets du mod, dès qu'ils existent.
        "realistic_survival:boiled_water"
        | "realistic_survival:filtered_water"
        | "realistic_survival:rain_water" => eau(Provenance::Pure),
        "realistic_survival:raw_water" => eau(Provenance::Lac),
        "realistic_survival:sea_water" => eau(Provenance::Mer),
        "realistic_survival:herbal_tea" => Boisson {
            chaleur: 0.5,
            ..b(6.0, 5.0)
        },
        "realistic_survival:rehydration_salts" => b(8.0, 6.0),
        "realistic_survival:cold_drink" => Boisson {
            chaleur: -0.5,
            ..b(6.0, 5.0)
        },
        "realistic_survival:fruit_juice" => b(7.0, 5.0),
        // La salaison donne soif (§10 C, lot E).
        "realistic_survival:salted_meat" | "realistic_survival:salted_fish" => b(-1.0, 0.0),
        _ => return None,
    })
}

/// Applique une boisson à la jauge.
pub fn boire(s: Soif, b: &Boisson) -> Soif {
    // min/max et non clamp : clamp panique sur une borne NaN, et une panique tue le jeu.
    // max puis min (et pas clamp) : un NaN donne 0 au lieu de paniquer.
    // Un niveau non fini repart d'une jauge pleine (`NaN.max(0.0)` vaudrait 0 : soif mortelle).
    let depart = if s.niveau.is_finite() { s.niveau } else { 20.0 };
    let ajout = if b.hydratation.is_finite() {
        b.hydratation
    } else {
        0.0
    };
    #[allow(clippy::manual_clamp)]
    let niveau = (depart + ajout).max(0.0).min(20.0);
    let reserve = (s.reserve + b.reserve).max(0.0).min(niveau);
    Soif { niveau, reserve }
}

/// Effets de la soif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffetsSoif {
    pub sprint_interdit: bool,
    pub regeneration_coupee: bool,
    pub lenteur: bool,
    pub degats: bool,
}

pub fn effets(s: &Soif) -> EffetsSoif {
    EffetsSoif {
        sprint_interdit: s.niveau <= SEUIL_MANQUE,
        regeneration_coupee: s.niveau <= SEUIL_MANQUE,
        lenteur: s.niveau <= SEUIL_LENTEUR,
        degats: s.niveau <= 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_salaison_donne_soif() {
        let b = boisson("realistic_survival:salted_fish").unwrap();
        let s = boire(Soif { niveau: 10.0, reserve: 2.0 }, &b);
        assert_eq!(s.niveau, 9.0);
        assert!(boisson("realistic_survival:smoked_fish").is_none());
    }

    fn besoins() -> Besoins {
        Besoins {
            t_res: 20.0,
            corps: EtatCorps::Normal,
            sprint: false,
            minage: false,
            maladie: 1.0,
        }
    }

    #[test]
    fn un_point_toutes_les_trois_minutes() {
        let s = consommer(
            Soif {
                niveau: 20.0,
                reserve: 0.0,
            },
            1.0,
            180.0,
            180.0,
        );
        assert!((s.niveau - 19.0).abs() < 1e-4);
    }

    #[test]
    fn la_reserve_part_d_abord() {
        let s = consommer(
            Soif {
                niveau: 20.0,
                reserve: 1.0,
            },
            1.0,
            360.0,
            180.0,
        );
        assert_eq!(s.reserve, 0.0);
        assert!((s.niveau - 19.0).abs() < 1e-4);
    }

    #[test]
    fn la_chaleur_et_le_sprint_font_boire() {
        assert_eq!(
            multiplicateur(&Besoins {
                t_res: 33.0,
                sprint: true,
                ..besoins()
            }),
            4.0
        );
        assert_eq!(
            multiplicateur(&Besoins {
                corps: EtatCorps::Frissons,
                ..besoins()
            }),
            1.0
        );
    }

    #[test]
    fn l_eau_de_mer_assoiffe() {
        let s = boire(
            Soif {
                niveau: 10.0,
                reserve: 0.0,
            },
            &boisson("realistic_survival:sea_water").unwrap(),
        );
        assert_eq!(s.niveau, 8.0);
    }

    #[test]
    fn les_seuils_de_la_soif() {
        assert!(
            effets(&Soif {
                niveau: 6.0,
                reserve: 0.0
            })
            .sprint_interdit
        );
        assert!(
            !effets(&Soif {
                niveau: 6.0,
                reserve: 0.0
            })
            .lenteur
        );
        assert!(
            effets(&Soif {
                niveau: 0.0,
                reserve: 0.0
            })
            .degats
        );
    }

    #[test]
    fn seule_l_eau_desaltere_et_sa_provenance_dit_le_risque() {
        // Une potion de soin ou de rapidité n'est pas de l'eau de lac.
        assert_eq!(boisson("minecraft:potion"), None);
        assert_eq!(eau(Provenance::Mer).eau, None);
        assert_eq!(eau(Provenance::Mer).hydratation, -2.0);
        assert_eq!(eau(Provenance::Pure).eau, None);
        assert_eq!(eau(Provenance::Inconnue).eau, Some(Provenance::Inconnue));
        assert_eq!(
            boisson("realistic_survival:raw_water").and_then(|b| b.eau),
            Some(Provenance::Lac)
        );
    }

    #[test]
    fn un_niveau_non_fini_repart_d_une_jauge_pleine() {
        let b = Boisson { hydratation: -3.0, reserve: 0.0, eau: None, chaleur: 0.0 };
        let s = boire(Soif { niveau: f32::NAN, reserve: 0.0 }, &b);
        assert_eq!(s.niveau, 17.0);
        let s = boire(Soif { niveau: f32::INFINITY, reserve: 0.0 }, &Boisson { hydratation: 0.0, ..b });
        assert_eq!(s.niveau, 20.0);
    }
}
