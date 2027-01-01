//! L'eau et la maladie de l'eau souillée (§9.2 à §9.4 de la conception) : provenance de l'eau,
//! gravité, incubation, stades, crises, guérison.

/// D'où vient une eau. Notée sur la bouteille au remplissage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    Souterraine,
    Riviere,
    Lac,
    Marais,
    Mer,
    /// Bouillie, filtrée ou de pluie.
    Pure,
    /// Bouteille sans provenance notée (coffre, chaudron, faite avant le mod) : comptée comme de l'eau de lac.
    Inconnue,
}

impl Provenance {
    pub const TOUTES: [Provenance; 7] = [
        Provenance::Souterraine,
        Provenance::Riviere,
        Provenance::Lac,
        Provenance::Marais,
        Provenance::Mer,
        Provenance::Pure,
        Provenance::Inconnue,
    ];

    /// Code gardé dans les données de la bouteille.
    pub fn code(self) -> &'static str {
        match self {
            Provenance::Souterraine => "souterraine",
            Provenance::Riviere => "riviere",
            Provenance::Lac => "lac",
            Provenance::Marais => "marais",
            Provenance::Mer => "mer",
            Provenance::Pure => "pure",
            Provenance::Inconnue => "inconnue",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Provenance> {
        Provenance::TOUTES.into_iter().find(|p| p.code() == code)
    }

    /// Ce que dit la bouteille.
    pub fn libelle(self) -> &'static str {
        match self {
            Provenance::Souterraine => "Eau souterraine : à faire bouillir",
            Provenance::Riviere => "Eau de rivière : à faire bouillir",
            Provenance::Lac => "Eau de lac : à faire bouillir",
            Provenance::Marais => "Eau de marais : très souillée, à faire bouillir",
            Provenance::Mer => "Eau de mer : salée, elle donne soif",
            // Bouillie, filtrée ou de pluie (lot B : le filtre et la pluie donnent la même eau).
            Provenance::Pure => "Eau potable : bouillie, filtrée ou de pluie",
            Provenance::Inconnue => "Eau d'origine inconnue : à faire bouillir",
        }
    }

    /// Une eau que le feu rend saine : ni déjà saine, ni salée (le sel reste).
    pub fn se_fait_bouillir(self) -> bool {
        !matches!(self, Provenance::Pure | Provenance::Mer)
    }

    /// Eau qui donne une maladie grave ou aggrave la soif : la bouteille le dit en rouge.
    pub fn dangereuse(self) -> bool {
        matches!(self, Provenance::Marais | Provenance::Mer)
    }

    /// Points de soif rendus par une bouteille.
    pub fn hydratation(self) -> f32 {
        match self {
            Provenance::Souterraine
            | Provenance::Riviere
            | Provenance::Lac
            | Provenance::Inconnue => 4.0,
            Provenance::Marais => 3.0,
            Provenance::Mer => -2.0,
            Provenance::Pure => 5.0,
        }
    }

    /// Risque d'être contaminé, pour un risque « eau de lac » donné par les réglages (30 % par défaut).
    pub fn risque(self, risque_lac: f32) -> f32 {
        let relatif = match self {
            Provenance::Souterraine => 5.0 / 30.0,
            Provenance::Riviere => 20.0 / 30.0,
            Provenance::Lac | Provenance::Inconnue => 1.0,
            Provenance::Marais => 2.0,
            Provenance::Mer | Provenance::Pure => 0.0,
        };
        (risque_lac * relatif).clamp(0.0, 1.0)
    }

    /// Gravité ajoutée par une contamination (§9.4).
    pub fn gravite(self) -> f32 {
        match self {
            Provenance::Souterraine => 15.0,
            Provenance::Riviere => 20.0,
            Provenance::Lac | Provenance::Inconnue => 25.0,
            Provenance::Marais => 35.0,
            Provenance::Mer | Provenance::Pure => 0.0,
        }
    }
}

/// La provenance d'une eau d'après l'endroit où on la puise : biome, ciel visible, hauteur, eau courante.
pub fn provenance_du_lieu(biome: &str, ciel: bool, y: i32, courante: bool) -> Provenance {
    let court = biome.rsplit(':').next().unwrap_or(biome);
    // Sous terre d'abord : une grotte sous un marais ou une plage donne de l'eau souterraine.
    if !ciel && y < 50 {
        Provenance::Souterraine
    } else if court.ends_with("ocean") || court.contains("beach") || court.contains("shore") {
        Provenance::Mer
    } else if court.contains("swamp") || court.contains("mangrove") {
        Provenance::Marais
    } else if court.contains("river") || courante {
        Provenance::Riviere
    } else {
        Provenance::Lac
    }
}

/// En dessous de ce niveau (sur 20), la soif ou la faim compte comme un manque : sprint coupé,
/// régénération coupée, maladie qui s'aggrave. Seule source de ce seuil.
pub const SEUIL_MANQUE: f32 = 6.0;

/// Gravité ajoutée par un aliment avarié.
pub const GRAVITE_AVARIE: f32 = 25.0;
/// Plafond de la gravité en difficulté « accessible » : jamais de stade 4.
const PLAFOND_ACCESSIBLE: f32 = 74.0;

/// Les stades de la maladie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stade {
    Saine,
    /// Malade sans le savoir.
    Incubation,
    Malaise,
    Gastro,
    Dysenterie,
    Epuisement,
}

impl Stade {
    /// Le nom montré au joueur, avec la place du stade sur quatre.
    pub fn nom(self) -> &'static str {
        match self {
            Stade::Saine | Stade::Incubation => "en bonne santé",
            Stade::Malaise => "mal au ventre (1/4)",
            Stade::Gastro => "gastro (2/4)",
            Stade::Dysenterie => "dysenterie (3/4)",
            Stade::Epuisement => "épuisement (4/4)",
        }
    }
}

/// La maladie d'un joueur.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Maladie {
    /// De 0 (sain) à 100.
    pub gravite: f32,
    /// Secondes d'incubation restantes.
    pub incubation: f32,
    /// Secondes pendant lesquelles les effets sont retirés (lait).
    pub calme: f32,
    /// Secondes pendant lesquelles la nausée est calmée (tisane).
    pub apaise: f32,
    /// Secondes écoulées dans la minute en cours, pour l'évolution.
    pub minute: f32,
    /// La dernière contamination vient d'un aliment avarié, pas de l'eau (E17 du lot E) : le HUD
    /// garde la cause.
    pub avarie: bool,
}

/// Ce que la maladie fait au joueur cette seconde. Les niveaux d'effet partent de 1 (0 : aucun).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Symptomes {
    pub faim: u8,
    pub faiblesse: u8,
    pub fatigue: u8,
    pub lenteur: u8,
    pub nausee: bool,
    pub obscurite: bool,
    /// Points de soif perdus par une crise cette seconde.
    pub perte_eau: f32,
    /// Points de faim perdus par une crise cette seconde.
    pub perte_faim: f32,
    /// Multiplicateur de la soif.
    pub soif: f32,
    /// Hausse de la température du corps visée, en °C.
    pub fievre: f32,
    pub sprint_interdit: bool,
    pub regeneration_coupee: bool,
}

impl Maladie {
    pub fn stade(&self) -> Stade {
        // Un NaN ferait échouer chaque comparaison et tomberait dans le stade le plus grave.
        if !self.gravite.is_finite() || !self.incubation.is_finite() || self.gravite <= 0.0 {
            Stade::Saine
        } else if self.incubation > 0.0 {
            Stade::Incubation
        } else if self.gravite < 25.0 {
            Stade::Malaise
        } else if self.gravite < 50.0 {
            Stade::Gastro
        } else if self.gravite < 75.0 {
            Stade::Dysenterie
        } else {
            Stade::Epuisement
        }
    }

    /// La plus forte gravité permise par la difficulté.
    pub fn plafond(accessible: bool) -> f32 {
        if accessible {
            PLAFOND_ACCESSIBLE
        } else {
            100.0
        }
    }

    /// Une contamination. `incubation` : secondes avant les premiers symptômes (tirées par l'appelant,
    /// de 4 à 8 minutes) ; `facteur` : celui de la difficulté. Pendant une maladie en cours, la moitié
    /// seulement s'ajoute, sans relancer l'incubation.
    pub fn contaminer(&mut self, gravite: f32, incubation: f32, facteur: f32, accessible: bool) {
        if gravite.is_nan() || gravite <= 0.0 {
            return;
        }
        let ajout = gravite * facteur.max(0.0);
        if self.gravite > 0.0 {
            self.gravite += ajout * 0.5;
        } else {
            self.gravite = ajout;
            self.incubation = incubation.max(0.0);
            self.minute = 0.0;
        }
        self.gravite = self.gravite.min(Maladie::plafond(accessible));
    }

    /// Un remède : la gravité baisse de `baisse`.
    pub fn soigner(&mut self, baisse: f32) {
        if self.gravite <= 0.0 {
            return;
        }
        self.gravite -= baisse.max(0.0);
        if self.gravite.is_nan() || self.gravite <= 0.0 {
            self.guerir();
        }
    }

    /// Guérison : la gravité tombe à zéro ; un remède pris reste actif jusqu'à son terme.
    fn guerir(&mut self) {
        *self = Maladie {
            calme: self.calme,
            apaise: self.apaise,
            ..Maladie::default()
        };
    }

    /// Un remède pris : `soigne` retire de la gravité ; `calme` (lait) retire les effets et
    /// `apaise` (tisane) la nausée, pendant autant de secondes.
    pub fn prendre(&mut self, r: Remede) {
        self.soigner(r.soigne);
        let duree = |actuel: f32, ajout: f32| {
            if ajout.is_finite() {
                actuel.max(ajout).min(600.0)
            } else {
                actuel
            }
        };
        self.calme = duree(self.calme, r.calme);
        self.apaise = duree(self.apaise, r.apaise);
    }

    /// Avance de `dt` secondes. `soif` et `faim` : niveaux sur 20.
    pub fn avancer(&mut self, dt: f32, soif: f32, faim: f32, facteur: f32, accessible: bool) {
        // Un `dt` infini bloquerait la boucle des minutes ; un `dt` négatif allongerait les compteurs.
        if !dt.is_finite() || dt <= 0.0 || !facteur.is_finite() {
            return;
        }
        self.calme = (self.calme - dt).max(0.0);
        self.apaise = (self.apaise - dt).max(0.0);
        if self.gravite <= 0.0 {
            return;
        }
        if self.incubation > 0.0 {
            self.incubation = (self.incubation - dt).max(0.0);
            return;
        }
        self.minute += dt;
        while self.minute >= 60.0 {
            self.minute -= 60.0;
            if soif > SEUIL_MANQUE {
                self.gravite -= 1.0;
            } else {
                self.gravite += facteur;
                if faim <= SEUIL_MANQUE {
                    self.gravite += facteur;
                }
            }
        }
        self.gravite = self.gravite.min(Maladie::plafond(accessible));
        if self.gravite.is_nan() || self.gravite <= 0.0 {
            self.guerir();
        }
    }

    /// Les symptômes de la seconde `seconde` (compteur de secondes du jeu). Les crises tombent à
    /// intervalle fixe ; le lait en retire les effets, la tisane la nausée, ni l'un ni l'autre la
    /// perte d'eau.
    pub fn symptomes(&self, seconde: i64) -> Symptomes {
        let mut s = self.symptomes_bruts(seconde);
        if self.calme > 0.0 {
            s = Symptomes {
                faim: 0,
                faiblesse: 0,
                fatigue: 0,
                lenteur: 0,
                nausee: false,
                obscurite: false,
                ..s
            };
        }
        if self.apaise > 0.0 {
            s.nausee = false;
        }
        s
    }

    fn symptomes_bruts(&self, seconde: i64) -> Symptomes {
        let dans = |periode: i64, duree: i64| seconde.rem_euclid(periode) < duree;
        let crise = |periode: i64| seconde.rem_euclid(periode) == 0;
        match self.stade() {
            Stade::Saine | Stade::Incubation => Symptomes {
                soif: 1.0,
                ..Symptomes::default()
            },
            Stade::Malaise => Symptomes {
                faim: if dans(120, 10) { 1 } else { 0 },
                nausee: dans(180, 4),
                soif: 1.5,
                ..Symptomes::default()
            },
            Stade::Gastro => Symptomes {
                faim: 1,
                faiblesse: 1,
                nausee: dans(90, 6),
                perte_eau: if crise(90) { 1.0 } else { 0.0 },
                soif: 2.0,
                regeneration_coupee: true,
                ..Symptomes::default()
            },
            Stade::Dysenterie => Symptomes {
                faiblesse: 1,
                fatigue: 1,
                lenteur: 1,
                nausee: dans(60, 8),
                perte_eau: if crise(60) { 2.0 } else { 0.0 },
                perte_faim: if crise(60) { 1.0 } else { 0.0 },
                soif: 3.0,
                fievre: 1.0,
                sprint_interdit: true,
                regeneration_coupee: true,
                ..Symptomes::default()
            },
            Stade::Epuisement => Symptomes {
                faiblesse: 2,
                fatigue: 2,
                lenteur: 2,
                nausee: dans(45, 10),
                obscurite: dans(45, 4),
                perte_eau: if crise(45) { 3.0 } else { 0.0 },
                soif: 3.0,
                fievre: 1.5,
                sprint_interdit: true,
                regeneration_coupee: true,
                ..Symptomes::default()
            },
        }
    }
}

/// Écart sous la température visée en deçà duquel la fièvre ne fait plus frissonner, en °C.
const ECART_FRISSONS: f32 = 0.3;

/// Frissons de fièvre : tant que le corps monte vers la température que la fièvre lui donne, il
/// frissonne (§9.4, accord de Kolann du 13/12/2026). Une fois la fièvre atteinte, les frissons cessent.
/// Ce que le joueur doit lire de sa fièvre : « frissons de fièvre » tant que le corps monte,
/// « fièvre » une fois monté, rien sans fièvre (G-E4).
pub fn mot_de_fievre(t_corps: f32, fievre: f32) -> Option<&'static str> {
    if fievre.is_nan() || fievre <= 0.0 {
        None
    } else if frissons_de_fievre(t_corps, fievre) {
        Some("frissons de fièvre")
    } else {
        Some("fièvre")
    }
}

pub fn frissons_de_fievre(t_corps: f32, fievre: f32) -> bool {
    fievre > 0.0 && t_corps.is_finite() && t_corps < 37.0 + fievre - ECART_FRISSONS
}

/// Ce qu'un objet consommé fait à la maladie.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Remede {
    /// Baisse de la gravité.
    pub soigne: f32,
    /// Secondes sans effets (lait).
    pub calme: f32,
    /// Secondes sans nausée (tisane).
    pub apaise: f32,
}

pub fn remede(id: &str) -> Remede {
    match id {
        "minecraft:milk_bucket" => Remede {
            calme: 60.0,
            ..Remede::default()
        },
        "realistic_survival:herbal_tea" => Remede {
            soigne: 10.0,
            apaise: 60.0,
            ..Remede::default()
        },
        "realistic_survival:rehydration_salts" => Remede {
            soigne: 5.0,
            ..Remede::default()
        },
        _ => Remede::default(),
    }
}

/// Baisse de la gravité après une nuit dans un lit.
pub const NUIT_AU_LIT: f32 = 20.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_provenance_suit_le_lieu() {
        assert_eq!(
            provenance_du_lieu("minecraft:ocean", true, 62, false),
            Provenance::Mer
        );
        assert_eq!(
            provenance_du_lieu("minecraft:mangrove_swamp", true, 62, false),
            Provenance::Marais
        );
        assert_eq!(
            provenance_du_lieu("minecraft:plains", false, 20, false),
            Provenance::Souterraine
        );
        assert_eq!(
            provenance_du_lieu("minecraft:river", true, 62, false),
            Provenance::Riviere
        );
        assert_eq!(
            provenance_du_lieu("minecraft:plains", true, 64, true),
            Provenance::Riviere
        );
        assert_eq!(
            provenance_du_lieu("minecraft:forest", true, 64, false),
            Provenance::Lac
        );
        assert_eq!(
            provenance_du_lieu("minecraft:stony_shore", true, 64, false),
            Provenance::Mer
        );
        assert_eq!(
            provenance_du_lieu("minecraft:mushroom_fields", true, 64, false),
            Provenance::Lac
        );
        for p in Provenance::TOUTES {
            assert_eq!(Provenance::depuis_code(p.code()), Some(p));
        }
        // On ne fait bouillir ni l'eau saine ni l'eau de mer, qui reste salée.
        assert!(!Provenance::Mer.se_fait_bouillir() && !Provenance::Pure.se_fait_bouillir());
        assert!(Provenance::Inconnue.se_fait_bouillir());
        assert_eq!(
            Provenance::Inconnue.risque(0.3),
            Provenance::Lac.risque(0.3)
        );
    }

    #[test]
    fn le_risque_suit_la_source() {
        assert!((Provenance::Lac.risque(0.3) - 0.3).abs() < 1e-6);
        assert!((Provenance::Souterraine.risque(0.3) - 0.05).abs() < 1e-6);
        assert!((Provenance::Marais.risque(0.3) - 0.6).abs() < 1e-6);
        assert_eq!(Provenance::Marais.risque(0.9), 1.0);
        assert_eq!(Provenance::Pure.risque(1.0), 0.0);
        assert_eq!(Provenance::Mer.hydratation(), -2.0);
    }

    #[test]
    fn l_incubation_cache_puis_revele() {
        let mut m = Maladie::default();
        m.contaminer(25.0, 300.0, 1.0, false);
        assert_eq!(m.stade(), Stade::Incubation);
        assert_eq!(
            m.symptomes(0),
            Symptomes {
                soif: 1.0,
                ..Symptomes::default()
            }
        );
        for _ in 0..299 {
            m.avancer(1.0, 20.0, 20.0, 1.0, false);
        }
        assert_eq!(m.stade(), Stade::Incubation);
        m.avancer(1.0, 20.0, 20.0, 1.0, false);
        assert_eq!(m.stade(), Stade::Gastro);
    }

    #[test]
    fn une_seconde_contamination_ajoute_la_moitie_sans_relancer_l_incubation() {
        let mut m = Maladie::default();
        m.contaminer(20.0, 300.0, 1.0, false);
        m.incubation = 10.0;
        m.contaminer(20.0, 300.0, 1.0, false);
        assert_eq!(m.gravite, 30.0);
        assert_eq!(m.incubation, 10.0);
    }

    #[test]
    fn boire_sain_guerit_et_la_soif_aggrave() {
        let mut m = Maladie {
            gravite: 25.0,
            ..Maladie::default()
        };
        // Hydraté : -1 par minute ; 25 minutes plus tard, guéri.
        for _ in 0..(25 * 60) {
            m.avancer(1.0, 15.0, 15.0, 1.0, false);
        }
        assert_eq!(m.stade(), Stade::Saine);
        let mut m = Maladie {
            gravite: 25.0,
            ..Maladie::default()
        };
        // Assoiffé et affamé : +2 par minute.
        for _ in 0..(10 * 60) {
            m.avancer(1.0, 5.0, 5.0, 1.0, false);
        }
        assert_eq!(m.gravite, 45.0);
    }

    #[test]
    fn en_accessible_jamais_de_stade_quatre() {
        let mut m = Maladie::default();
        m.contaminer(35.0, 0.0, 0.6, true);
        assert!((m.gravite - 21.0).abs() < 1e-4);
        for _ in 0..(200 * 60) {
            m.avancer(1.0, 0.0, 0.0, 0.6, true);
        }
        assert_eq!(m.gravite, 74.0);
        assert_eq!(m.stade(), Stade::Dysenterie);
    }

    #[test]
    fn les_stades_degradent_le_joueur() {
        let gastro = Maladie {
            gravite: 30.0,
            ..Maladie::default()
        };
        assert_eq!(gastro.symptomes(90).perte_eau, 1.0);
        assert!(gastro.symptomes(90).nausee && gastro.symptomes(1).faiblesse == 1);
        assert_eq!(gastro.symptomes(91).perte_eau, 0.0);
        let dys = Maladie {
            gravite: 60.0,
            ..Maladie::default()
        };
        let s = dys.symptomes(120);
        assert!(s.sprint_interdit && s.fievre == 1.0 && s.perte_eau == 2.0 && s.perte_faim == 1.0);
        let fin = Maladie {
            gravite: 90.0,
            ..Maladie::default()
        };
        assert!(fin.symptomes(45).obscurite && fin.symptomes(45).faiblesse == 2);
    }

    #[test]
    fn le_lait_calme_sans_guerir() {
        let mut m = Maladie {
            gravite: 30.0,
            ..Maladie::default()
        };
        m.prendre(remede("minecraft:milk_bucket"));
        assert_eq!(m.gravite, 30.0);
        let s = m.symptomes(90);
        assert!(!s.nausee && s.faim == 0 && s.faiblesse == 0 && s.perte_eau == 1.0);
        // La tisane soigne un peu et calme la nausée seule.
        let mut t = Maladie {
            gravite: 30.0,
            ..Maladie::default()
        };
        t.prendre(remede("realistic_survival:herbal_tea"));
        assert_eq!(t.gravite, 20.0);
        let s = Maladie {
            gravite: 30.0,
            apaise: 10.0,
            ..Maladie::default()
        }
        .symptomes(90);
        assert!(!s.nausee && s.faiblesse == 1 && s.perte_eau == 1.0);
        m.soigner(NUIT_AU_LIT + 20.0);
        assert_eq!(m.stade(), Stade::Saine);
    }

    #[test]
    fn rien_d_absurde_ne_passe() {
        let mut m = Maladie::default();
        m.contaminer(f32::NAN, 300.0, 1.0, false);
        assert_eq!(m.gravite, 0.0);
        m.contaminer(25.0, f32::NAN, f32::NAN, false);
        assert!(m.gravite.is_finite() && m.gravite >= 0.0);
        m.prendre(Remede {
            soigne: f32::NAN,
            calme: f32::INFINITY,
            apaise: 1e9,
        });
        assert!(m.calme <= 600.0 && m.apaise <= 600.0 && m.gravite.is_finite());
    }

    #[test]
    fn la_fievre_fait_frissonner_tant_que_le_corps_monte() {
        assert!(frissons_de_fievre(37.0, 1.0));
        assert!(frissons_de_fievre(37.6, 1.0));
        assert!(!frissons_de_fievre(37.8, 1.0));
        assert!(!frissons_de_fievre(36.0, 0.0));
        assert!(!frissons_de_fievre(f32::NAN, 1.5));
    }

    #[test]
    fn une_gravite_non_finie_est_saine() {
        let m = Maladie { gravite: f32::NAN, ..Maladie::default() };
        assert_eq!(m.stade(), Stade::Saine);
        let m = Maladie { gravite: 40.0, incubation: f32::NAN, ..Maladie::default() };
        assert_eq!(m.stade(), Stade::Saine);
    }

    #[test]
    fn avancer_refuse_un_pas_non_fini_ou_negatif() {
        let malade = Maladie { gravite: 40.0, ..Maladie::default() };
        for (dt, facteur) in [(f32::INFINITY, 1.0), (f32::NAN, 1.0), (-60.0, 1.0), (0.0, 1.0), (60.0, f32::NAN)] {
            let mut m = malade;
            // Un `dt` infini bouclerait sans fin : le test finirait par un délai dépassé.
            m.avancer(dt, 0.0, 0.0, facteur, false);
            assert_eq!(m, malade, "dt {dt}, facteur {facteur}");
        }
    }

    #[test]
    fn l_eau_sous_terre_est_souterraine_meme_sous_un_marais_ou_une_plage() {
        assert_eq!(provenance_du_lieu("minecraft:swamp", false, -40, false), Provenance::Souterraine);
        assert_eq!(provenance_du_lieu("minecraft:beach", false, 20, false), Provenance::Souterraine);
        assert_eq!(provenance_du_lieu("minecraft:deep_ocean", false, 30, false), Provenance::Souterraine);
        assert_eq!(provenance_du_lieu("minecraft:warm_ocean", true, 40, false), Provenance::Mer);
        // Un biome de mod qui contient « ocean » sans en être un.
        assert_eq!(provenance_du_lieu("mod:oceanside_meadow", true, 64, false), Provenance::Lac);
    }

    #[test]
    fn la_fievre_se_dit_frissons_puis_fievre() {
        assert_eq!(mot_de_fievre(37.0, 1.0), Some("frissons de fièvre"));
        assert_eq!(mot_de_fievre(37.9, 1.0), Some("fièvre"));
        assert_eq!(mot_de_fievre(37.0, 0.0), None);
        assert_eq!(mot_de_fievre(37.0, f32::NAN), None);
    }
}