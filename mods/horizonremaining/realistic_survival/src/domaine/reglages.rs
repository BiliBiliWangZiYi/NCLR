//! Chiffres de départ du mod, lus dans `config/realistic_survival.toml`.
//!
//! Le lecteur ne connaît qu'un sous-ensemble de TOML : des sections `[nom]`, des lignes
//! `clé = valeur` (nombre, booléen, chaîne entre guillemets) et des commentaires `#`. Une clé
//! inconnue ou une valeur illisible est ignorée et signalée ; la valeur par défaut reste.

use std::collections::BTreeMap;

use super::musique::{ReglagesMusique, Situation};

/// Multiplicateur de difficulté (§13 du document de conception).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Difficulte {
    Accessible,
    Moderee,
    Exigeante,
}

impl Difficulte {
    pub fn facteur(self) -> f32 {
        match self {
            Difficulte::Accessible => 0.6,
            Difficulte::Moderee => 1.0,
            Difficulte::Exigeante => 1.4,
        }
    }

    /// Coefficient des écarts du climat (saison et jour/nuit) autour de la moyenne annuelle : facile
    /// aux normales réelles (×1), normale ×1,2, difficile ×1,4. Décision de Kolann du 16/12/2026
    /// (« Plus doux 1,2 / 1,4 »), après le calcul des effets à ×1,4 et ×1,8 (désert à 53 °C).
    pub fn amplitude_climat(self) -> f32 {
        match self {
            Difficulte::Accessible => 1.0,
            Difficulte::Moderee => 1.2,
            Difficulte::Exigeante => 1.4,
        }
    }
}

/// Calcul de la température des abris (§8.2 et §8.5 de la conception, ADR 0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeleHabitat {
    /// Chaleur simulée bloc par bloc autour du joueur.
    Thermique,
    /// Ancien calcul : pièce close, sources, volume et isolation moyenne.
    Simple,
}

#[derive(Clone, Debug)]
pub struct Modules {
    pub temperature: bool,
    pub saisons: bool,
    pub meteo: bool,
    pub habitat: bool,
    pub hydratation: bool,
    pub nutrition: bool,
    pub cultures: bool,
    pub elevage: bool,
    pub ambiance: bool,
    /// Qualité de l'air des pièces closes et des profondeurs (§8.4) ; coupé, l'air est toujours bon.
    pub air: bool,
    /// Fraîcheur des vivres (§10 C) : les aliments vieillissent et s'avarient ; coupé, ils se
    /// gardent sans limite (le tonneau, le séchoir et la meule servent encore).
    pub conservation: bool,
    /// Neige au sol (lot « sol ») : le mod pose la couche de neige du jeu là où l'air gèle pendant
    /// une précipitation, et la fait fondre au redoux ; coupé, il n'y touche plus.
    pub neige: bool,
    /// Feuilles mortes au sol (lot « sol ») : la litière du jeu sous les arbres à feuilles caduques
    /// en automne, décomposée ensuite ; coupé, le mod n'y touche plus.
    pub feuilles: bool,
    /// Jour des saisons : la vraie durée du jour (lever et coucher selon la date, latitude 46°),
    /// l'horloge du jeu avance plus ou moins vite le jour et la nuit, et le mod dessine le soleil,
    /// la lune et les étoiles à leur hauteur de la saison. Coupé, ou saisons coupées : le jour du
    /// jeu (12 h de jour), soleil au zénith à midi.
    pub jour_saisons: bool,
}

/// Le soleil, la lune et les étoiles du mod (réglage du client, `[ambiance] astres_du_mod`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Astres {
    /// Dessinés si le soleil du jeu est bien masqué (pack « astres » du mod au-dessus des autres) et
    /// si aucun pack de shaders ne dessine le ciel.
    Auto,
    /// Toujours dessinés (le pack « astres » est déclaré) ; à vos risques avec un pack de shaders.
    Oui,
    /// Jamais : le pack « astres » n'est pas déclaré, le ciel est celui du jeu (soleil au zénith).
    Non,
}

impl Modules {
    /// Le jour des saisons agit-il ? Il suit la date : sans saisons, il n'a pas de sens.
    pub fn jour_des_saisons(&self) -> bool {
        self.jour_saisons && self.saisons
    }
}

#[derive(Clone, Debug)]
pub struct Reglages {
    pub modules: Modules,
    pub difficulte: Difficulte,
    // Saisons
    pub jours_par_saison: u32,
    /// Part de l'écart de la durée du jour à 12 h gardée, de 0 (toujours 12 h) à 1 (vrai jour à
    /// 46° de latitude). Lue par le serveur, envoyée au client (`[saisons] amplitude_jour`, en %).
    pub amplitude_jour: f32,
    // Corps
    pub confort_bas: f32,
    pub confort_haut: f32,
    pub k_base: f32,
    pub acclimatation_max: f32,
    pub seuil_frissons: f32,
    pub seuil_hypothermie: f32,
    pub seuil_hypothermie_severe: f32,
    pub seuil_mort_froid: f32,
    pub seuil_chaud: f32,
    pub seuil_hyperthermie: f32,
    pub seuil_coup_de_chaleur: f32,
    pub seuil_mort_chaud: f32,
    // Climat
    pub altitude_mer: f32,
    pub blocs_par_degre: f32,
    pub temperature_cave: f32,
    pub temperature_nether: f32,
    pub temperature_end: f32,
    /// Coefficient de l'écart des saisons à la moyenne annuelle (`[climat] amplitude_saisons`, 0,5 à
    /// 2) ; `None` (« auto ») : celui de la difficulté. Lu par `amplitudes_climat` seulement.
    pub amplitude_saisons: Option<f32>,
    /// Coefficient de l'écart du jour et de la nuit, rayonnement nocturne compris
    /// (`[climat] amplitude_jour_nuit`, 0,5 à 2) ; `None` (« auto ») : celui de la difficulté.
    pub amplitude_jour_nuit: Option<f32>,
    /// L'hiver des familles tempérées (`[climat] hiver_tempere`) : franc (-12 °C au cœur de l'hiver
    /// autour de la moyenne, décision de Kolann du 16/12/2026) ou doux (-7 °C, les normales du centre
    /// de la France). `true` : doux. Lu par `climat::Profil::du_biome` seulement (revue E9).
    pub hiver_tempere_doux: bool,
    /// Surcharges par biome, en °C (section `[biomes]`).
    pub biomes: BTreeMap<String, f32>,
    // Habitat
    pub modele_habitat: ModeleHabitat,
    /// Part du rayonnement des feux proches encore ressentie dans une pièce (modèle thermique).
    pub rayonnement_interieur: f32,
    /// Multiplie la réserve de froid des blocs de glace et le froid qu'une source perd pour geler : 2
    /// fait durer deux fois plus la glace et le gel (§8.5).
    pub reserve_glace: f32,
    // Hydratation
    pub secondes_par_point_soif: f32,
    pub chance_contamination: f32,
    // Nutrition
    pub secondes_par_point_nutrition: f32,
    // Ambiance (côté client)
    pub intensite_ambiance: f32,
    /// Les feuillus caducs roussissent puis brunissent (`[ambiance] feuillus`, côté client, revue
    /// E9). Coupé : leur feuillage suit l'ancienne règle de l'herbe, et le bouleau garde sa couleur.
    pub feuillus: bool,
    pub sons_ambiance: bool,
    pub astres: Astres,
    // Vent qui pousse (section `[vent]`, `domaine::vent`).
    pub vent_actif: bool,
    /// Multiplie la poussée, de `FORCE_VENT_MIN` à `FORCE_VENT_MAX`.
    pub force_vent: f32,
    // Musique d'ambiance (section `[musique]`, `domaine::musique`, côté client + seuils serveur).
    pub musique: ReglagesMusique,
}

/// Bornes du réglage `[vent] force`.
pub const FORCE_VENT_MIN: f32 = 0.0;
pub const FORCE_VENT_MAX: f32 = 2.0;

impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            modules: Modules {
                temperature: true,
                saisons: true,
                meteo: true,
                habitat: true,
                hydratation: true,
                nutrition: true,
                cultures: true,
                elevage: true,
                ambiance: true,
                air: true,
                conservation: true,
                neige: true,
                feuilles: true,
                jour_saisons: true,
            },
            difficulte: Difficulte::Moderee,
            jours_par_saison: 28,
            amplitude_jour: 1.0,
            confort_bas: 15.0,
            confort_haut: 26.0,
            k_base: 0.004,
            acclimatation_max: 4.0,
            seuil_frissons: 36.5,
            seuil_hypothermie: 35.0,
            seuil_hypothermie_severe: 32.0,
            seuil_mort_froid: 28.0,
            seuil_chaud: 37.5,
            seuil_hyperthermie: 38.0,
            seuil_coup_de_chaleur: 39.5,
            seuil_mort_chaud: 41.0,
            altitude_mer: 63.0,
            blocs_par_degre: 15.0,
            temperature_cave: 12.0,
            temperature_nether: 60.0,
            temperature_end: -10.0,
            amplitude_saisons: None,
            amplitude_jour_nuit: None,
            hiver_tempere_doux: false,
            biomes: BTreeMap::new(),
            modele_habitat: ModeleHabitat::Thermique,
            rayonnement_interieur: 0.5,
            reserve_glace: 1.0,
            secondes_par_point_soif: 180.0,
            chance_contamination: 0.30,
            secondes_par_point_nutrition: 300.0,
            intensite_ambiance: 0.7,
            feuillus: true,
            // Les sons du mod ne sont pas encore produits (décision : sons générés).
            sons_ambiance: false,
            astres: Astres::Auto,
            vent_actif: true,
            force_vent: 1.0,
            musique: ReglagesMusique::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Valeur {
    Nombre(f32),
    Booleen(bool),
    Texte(String),
}

fn lire_valeur(brut: &str) -> Option<Valeur> {
    let brut = brut.trim();
    if brut == "true" {
        return Some(Valeur::Booleen(true));
    }
    if brut == "false" {
        return Some(Valeur::Booleen(false));
    }
    for guillemet in ['"', '\''] {
        if let Some(reste) = brut.strip_prefix(guillemet) {
            return reste
                .strip_suffix(guillemet)
                .map(|t| Valeur::Texte(t.to_string()));
        }
    }
    brut.replace('_', "")
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .map(Valeur::Nombre)
}

/// Coupe un texte trop long pour un message (sur une limite de caractère).
fn court(texte: &str, max: usize) -> String {
    match texte.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &texte[..i]),
        None => texte.to_string(),
    }
}

/// « Modérée » → « moderee » : un francophone écrira l'accent.
fn sans_accents(texte: &str) -> String {
    texte
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'ù' | 'û' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Retire un commentaire `#` qui n'est pas dans une chaîne (entre guillemets ou apostrophes).
fn sans_commentaire(ligne: &str) -> &str {
    let mut ouverte: Option<char> = None;
    for (i, c) in ligne.char_indices() {
        match (c, ouverte) {
            ('"' | '\'', None) => ouverte = Some(c),
            (c, Some(o)) if c == o => ouverte = None,
            ('#', None) => return &ligne[..i],
            _ => {}
        }
    }
    ligne
}

/// Lignes lues au plus dans un fichier de réglages.
const LIGNES_MAX: usize = 2000;

/// Bornes des coefficients d'amplitude du climat. Au-delà de 2, le désert passe 60 °C et les sommets
/// -50 °C (revue S5, E8 b) : choix de Claude du 16/12/2026, à valider par Kolann.
pub const AMPLITUDE_CLIMAT_MIN: f32 = 0.5;
pub const AMPLITUDE_CLIMAT_MAX: f32 = 2.0;
/// Les plages de survie des bêtes (`elevage::ESPECES`) sont calées pour qu'aucune ne meure dans son
/// biome de naissance jusqu'à ce coefficient des saisons (revue S7) ; au-delà, le journal avertit.
pub const AMPLITUDE_PLAGES_BETES: f32 = 1.4;

impl Reglages {
    /// Le vent du mod souffle-t-il : `[vent] actif` et le module Météo allumé (revue F9 : la seule
    /// règle, lue par la poussée, le serveur et la commande d'essai).
    pub fn vent_souffle(&self) -> bool {
        self.vent_actif && self.modules.meteo
    }

    /// Coefficients (saisons, jour et nuit) appliqués aux écarts du climat : le réglage du serveur
    /// s'il en donne un, sinon celui de la difficulté (`Difficulte::amplitude_climat`). La seule règle
    /// du coefficient ; `climat::Profil::du_biome` l'applique, tout le reste lit le profil.
    pub fn amplitudes_climat(&self) -> (f32, f32) {
        let auto = self.difficulte.amplitude_climat();
        let lu = |v: Option<f32>| match v {
            Some(k) if k.is_finite() => k.clamp(AMPLITUDE_CLIMAT_MIN, AMPLITUDE_CLIMAT_MAX),
            _ => auto,
        };
        (lu(self.amplitude_saisons), lu(self.amplitude_jour_nuit))
    }

    /// Le coefficient des saisons dépasse celui des plages des bêtes (`AMPLITUDE_PLAGES_BETES`) :
    /// des bêtes peuvent mourir dans leur biome de naissance (revue S7).
    pub fn au_dela_des_plages_des_betes(&self) -> bool {
        self.amplitudes_climat().0 > AMPLITUDE_PLAGES_BETES + 1e-4
    }

    /// D'où viennent les coefficients du climat : `None` si l'un d'eux est réglé à la main dans
    /// `[climat]`, sinon la difficulté (pour le journal, la console et `/survie saison`, revue S2, E6).
    pub fn origine_climat(&self) -> Option<Difficulte> {
        let regle = |v: Option<f32>| v.is_some_and(f32::is_finite);
        (!regle(self.amplitude_saisons) && !regle(self.amplitude_jour_nuit)).then_some(self.difficulte)
    }

    /// Les réglages par défaut, climat aux normales réelles (×1) : la référence des tests du climat
    /// et des tableaux du cahier (§7.2).
    pub fn aux_normales() -> Reglages {
        Reglages {
            amplitude_saisons: Some(1.0),
            amplitude_jour_nuit: Some(1.0),
            ..Reglages::default()
        }
    }

    /// Lit un texte de réglages. Renvoie les réglages et la liste des lignes refusées.
    pub fn depuis_texte(texte: &str) -> (Reglages, Vec<String>) {
        let mut r = Reglages::default();
        let mut refus = Vec::new();
        let mut section = String::new();
        // Un fichier énorme est lu en partie seulement : 2 000 lignes suffisent largement.
        for (n, ligne) in texte.lines().enumerate().take(LIGNES_MAX) {
            let ligne = &court(ligne, 200);
            let ligne = sans_commentaire(ligne).trim();
            if ligne.is_empty() {
                continue;
            }
            if let Some(nom) = ligne.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = nom.trim().to_string();
                continue;
            }
            let Some((cle, valeur)) = ligne.split_once('=') else {
                refus.push(format!(
                    "ligne {} : « {} » n'est pas de la forme « clé = valeur »",
                    n + 1,
                    court(ligne, 60)
                ));
                continue;
            };
            let cle = cle.trim().trim_matches(['"', '\'']);
            let Some(valeur) = lire_valeur(valeur) else {
                let brut = valeur.split('#').next().unwrap_or_default().trim();
                let conseil = if brut.contains(',') && brut.replace(',', ".").parse::<f64>().is_ok()
                {
                    format!(
                        " : écrivez le nombre avec un point ({})",
                        brut.replace(',', ".")
                    )
                } else if !brut.is_empty() && brut.chars().all(|c| c.is_alphabetic() || c == '_') {
                    format!(
                        " : un texte s'écrit entre guillemets ({cle} = \"{}\")",
                        court(brut, 30)
                    )
                } else {
                    String::new()
                };
                refus.push(format!(
                    "ligne {} : [{section}] {cle} illisible{conseil} ; valeur par défaut gardée",
                    n + 1
                ));
                continue;
            };
            if let Err(raison) = r.appliquer(&section, cle, valeur) {
                refus.push(format!(
                    "ligne {} : {} ; valeur par défaut gardée",
                    n + 1,
                    raison
                ));
            }
        }
        if texte.lines().nth(LIGNES_MAX).is_some() {
            refus.push(format!(
                "le fichier dépasse {LIGNES_MAX} lignes : la suite est ignorée"
            ));
        }
        r.verifier_ordre(&mut refus);
        (r, refus)
    }

    /// Les seuils et la zone de confort doivent rester dans l'ordre ; sinon on revient aux défauts.
    fn verifier_ordre(&mut self, refus: &mut Vec<String>) {
        let s = [
            self.seuil_mort_froid,
            self.seuil_hypothermie_severe,
            self.seuil_hypothermie,
            self.seuil_frissons,
            self.seuil_chaud,
            self.seuil_hyperthermie,
            self.seuil_coup_de_chaleur,
            self.seuil_mort_chaud,
        ];
        if s.windows(2).any(|w| w[0] >= w[1]) {
            let d = Reglages::default();
            self.seuil_mort_froid = d.seuil_mort_froid;
            self.seuil_hypothermie_severe = d.seuil_hypothermie_severe;
            self.seuil_hypothermie = d.seuil_hypothermie;
            self.seuil_frissons = d.seuil_frissons;
            self.seuil_chaud = d.seuil_chaud;
            self.seuil_hyperthermie = d.seuil_hyperthermie;
            self.seuil_coup_de_chaleur = d.seuil_coup_de_chaleur;
            self.seuil_mort_chaud = d.seuil_mort_chaud;
            refus.push(
                "seuils du corps dans le désordre (il faut mort_froid < hypothermie_severe < hypothermie < \
                 frissons < chaud < hyperthermie < coup_de_chaleur < mort_chaud) ; seuils par défaut gardés"
                    .into(),
            );
        }
        if self.confort_bas >= self.confort_haut {
            let d = Reglages::default();
            self.confort_bas = d.confort_bas;
            self.confort_haut = d.confort_haut;
            refus.push("confort_bas doit être plus petit que confort_haut ; zone de confort par défaut gardée".into());
        }
        if self.musique.silence_min_s > self.musique.silence_max_s {
            let d = ReglagesMusique::default();
            self.musique.silence_min_s = d.silence_min_s;
            self.musique.silence_max_s = d.silence_max_s;
            refus.push("musique.silence_min_s doit être inférieur ou égal à silence_max_s ; silences par défaut gardés".into());
        }
        if self.musique.aube_debut >= self.musique.aube_fin {
            let d = ReglagesMusique::default();
            self.musique.aube_debut = d.aube_debut;
            self.musique.aube_fin = d.aube_fin;
            refus.push("musique.aube_debut doit être plus petit que aube_fin ; plage d'aube par défaut gardée".into());
        }
        if self.musique.crepuscule_debut >= self.musique.crepuscule_fin {
            let d = ReglagesMusique::default();
            self.musique.crepuscule_debut = d.crepuscule_debut;
            self.musique.crepuscule_fin = d.crepuscule_fin;
            refus.push("musique.crepuscule_debut doit être plus petit que crepuscule_fin ; plage de crépuscule par défaut gardée".into());
        }
    }

    fn appliquer(&mut self, section: &str, cle: &str, v: Valeur) -> Result<(), String> {
        use Valeur::*;
        const SECTIONS: [&str; 12] = [
            "general",
            "modules",
            "saisons",
            "corps",
            "climat",
            "biomes",
            "habitat",
            "hydratation",
            "nutrition",
            "ambiance",
            "vent",
            "musique",
        ];
        if section.is_empty() {
            return Err(format!(
                "clé « {} » hors section ; placez-la sous l'une de : {}",
                court(cle, 40),
                SECTIONS.join(", ")
            ));
        }
        if !SECTIONS.contains(&section) {
            return Err(format!(
                "section [{}] inconnue (sections : {})",
                court(section, 40),
                SECTIONS.join(", ")
            ));
        }
        // Une valeur hors bornes dit les bornes attendues.
        let borne = |n: f32, min: f32, max: f32| -> Result<f32, String> {
            if (min..=max).contains(&n) {
                Ok(n)
            } else {
                Err(format!(
                    "{section}.{cle} = {n} est hors bornes (attendu : de {min} à {max})"
                ))
            }
        };
        let temperature = |n: f32| borne(n, -60.0, 120.0);
        let seuil = |n: f32| borne(n, 20.0, 45.0);
        let entier = |n: f32, min: u32, max: u32| -> Result<u32, String> {
            let n = borne(n, min as f32, max as f32)?;
            if n.fract() != 0.0 {
                return Err(format!("{section}.{cle} = {n} doit être un nombre entier"));
            }
            Ok(n as u32)
        };
        let biomes = self.biomes.len();
        let m = &mut self.modules;
        match (section, cle, v) {
            ("modules", "temperature", Booleen(b)) => m.temperature = b,
            ("modules", "saisons", Booleen(b)) => m.saisons = b,
            ("modules", "meteo", Booleen(b)) => m.meteo = b,
            ("modules", "habitat", Booleen(b)) => m.habitat = b,
            ("modules", "hydratation", Booleen(b)) => m.hydratation = b,
            ("modules", "nutrition", Booleen(b)) => m.nutrition = b,
            ("modules", "cultures", Booleen(b)) => m.cultures = b,
            ("modules", "elevage", Booleen(b)) => m.elevage = b,
            ("modules", "ambiance", Booleen(b)) => m.ambiance = b,
            ("modules", "air", Booleen(b)) => m.air = b,
            ("modules", "conservation", Booleen(b)) => m.conservation = b,
            ("modules", "neige", Booleen(b)) => m.neige = b,
            ("modules", "feuilles", Booleen(b)) => m.feuilles = b,
            ("modules", "jour_saisons", Booleen(b)) => m.jour_saisons = b,
            ("general", "difficulte", Texte(t)) => {
                self.difficulte = match sans_accents(&t).as_str() {
                    "accessible" => Difficulte::Accessible,
                    "moderee" => Difficulte::Moderee,
                    "exigeante" => Difficulte::Exigeante,
                    _ => {
                        return Err(format!(
                            "difficulte = \"{}\" inconnue (attendu : accessible, moderee ou exigeante)",
                            court(&t, 30)
                        ));
                    }
                }
            }
            ("saisons", "jours_par_saison", Nombre(n)) => {
                let n = borne(n, 1.0, 10_000.0)?;
                if n.fract() != 0.0 {
                    return Err(format!(
                        "saisons.jours_par_saison = {n} doit être un nombre entier de jours"
                    ));
                }
                self.jours_par_saison = n as u32
            }
            ("saisons", "amplitude_jour", Nombre(n)) => self.amplitude_jour = borne(n, 0.0, 100.0)? / 100.0,
            ("corps", "confort_bas", Nombre(n)) => self.confort_bas = temperature(n)?,
            ("corps", "confort_haut", Nombre(n)) => self.confort_haut = temperature(n)?,
            ("corps", "k_base", Nombre(n)) => self.k_base = borne(n, 0.0001, 0.5)?,
            ("corps", "acclimatation_max", Nombre(n)) => {
                self.acclimatation_max = borne(n, 0.0, 15.0)?
            }
            ("corps", "seuil_frissons", Nombre(n)) => self.seuil_frissons = seuil(n)?,
            ("corps", "seuil_hypothermie", Nombre(n)) => self.seuil_hypothermie = seuil(n)?,
            ("corps", "seuil_hypothermie_severe", Nombre(n)) => {
                self.seuil_hypothermie_severe = seuil(n)?
            }
            ("corps", "seuil_mort_froid", Nombre(n)) => self.seuil_mort_froid = seuil(n)?,
            ("corps", "seuil_chaud", Nombre(n)) => self.seuil_chaud = seuil(n)?,
            ("corps", "seuil_hyperthermie", Nombre(n)) => self.seuil_hyperthermie = seuil(n)?,
            ("corps", "seuil_coup_de_chaleur", Nombre(n)) => self.seuil_coup_de_chaleur = seuil(n)?,
            ("corps", "seuil_mort_chaud", Nombre(n)) => self.seuil_mort_chaud = seuil(n)?,
            ("climat", "altitude_mer", Nombre(n)) => self.altitude_mer = borne(n, -64.0, 320.0)?,
            ("climat", "blocs_par_degre", Nombre(n)) => {
                self.blocs_par_degre = borne(n, 1.0, 1000.0)?
            }
            ("climat", "temperature_cave", Nombre(n)) => self.temperature_cave = temperature(n)?,
            ("climat", "temperature_nether", Nombre(n)) => {
                self.temperature_nether = temperature(n)?
            }
            ("climat", "temperature_end", Nombre(n)) => self.temperature_end = temperature(n)?,
            ("climat", c @ ("amplitude_saisons" | "amplitude_jour_nuit"), v) => {
                let k = match v {
                    Nombre(n) => Some(borne(n, AMPLITUDE_CLIMAT_MIN, AMPLITUDE_CLIMAT_MAX)?),
                    Texte(t) if sans_accents(&t) == "auto" => None,
                    _ => {
                        return Err(format!(
                            "climat.{c} : attendu \"auto\" ou un nombre de {AMPLITUDE_CLIMAT_MIN} à {AMPLITUDE_CLIMAT_MAX}"
                        ));
                    }
                };
                if c == "amplitude_saisons" {
                    self.amplitude_saisons = k;
                } else {
                    self.amplitude_jour_nuit = k;
                }
            }
            ("climat", "hiver_tempere", Texte(t)) => {
                self.hiver_tempere_doux = match sans_accents(&t).as_str() {
                    "franc" => false,
                    "doux" => true,
                    _ => {
                        return Err(format!(
                            "climat.hiver_tempere = \"{}\" inconnu (attendu : franc ou doux)",
                            court(&t, 30)
                        ));
                    }
                }
            }
            ("biomes", id, Nombre(n)) => {
                if !id.contains(':') || id.len() > 96 {
                    return Err(format!(
                        "biome « {} » : un identifiant a la forme espace:nom, en 96 caractères au plus \
                         (par exemple minecraft:{})",
                        court(id, 60),
                        court(id.rsplit(':').next().unwrap_or(id), 40)
                    ));
                }
                if !id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./:".contains(c))
                {
                    return Err(format!(
                        "biome « {} » : un identifiant s'écrit en minuscules, chiffres et _ - . / : (par exemple minecraft:forest)",
                        court(id, 60)
                    ));
                }
                if biomes >= 512 && !self.biomes.contains_key(id) {
                    return Err("plus de 512 biomes surchargés ; les suivants sont ignorés".into());
                }
                // Moyenne annuelle d'un biome de surface : la saison et le jour s'y ajoutent encore.
                self.biomes.insert(id.to_string(), borne(n, -50.0, 50.0)?);
            }
            ("habitat", "modele", Texte(t)) => {
                self.modele_habitat = match sans_accents(&t).as_str() {
                    "thermique" => ModeleHabitat::Thermique,
                    "simple" => ModeleHabitat::Simple,
                    _ => {
                        return Err(format!(
                            "habitat.modele = \"{}\" inconnu (attendu : thermique ou simple)",
                            court(&t, 30)
                        ));
                    }
                }
            }
            ("habitat", "rayonnement_interieur", Nombre(n)) => {
                self.rayonnement_interieur = borne(n, 0.0, 1.0)?
            }
            ("habitat", "reserve_glace", Nombre(n)) => self.reserve_glace = borne(n, 0.001, 100.0)?,
            ("hydratation", "secondes_par_point", Nombre(n)) => {
                self.secondes_par_point_soif = borne(n, 1.0, 86_400.0)?
            }
            ("hydratation", "chance_contamination", Nombre(n)) => {
                self.chance_contamination = borne(n, 0.0, 1.0)?
            }
            ("nutrition", "secondes_par_point", Nombre(n)) => {
                self.secondes_par_point_nutrition = borne(n, 1.0, 86_400.0)?
            }
            ("ambiance", "intensite", Nombre(n)) => self.intensite_ambiance = borne(n, 0.0, 1.0)?,
            // Ancienne clé (durée du jour dessinée seulement), remplacée par `modules.jour_saisons` :
            // lue sans rien changer, pour qu'un fichier écrit avant ne se plaigne pas.
            ("ambiance", "duree_jour_apparente", Booleen(_)) => {}
            ("ambiance", "sons", Booleen(b)) => self.sons_ambiance = b,
            ("ambiance", "feuillus", Booleen(b)) => self.feuillus = b,
            ("ambiance", "astres_du_mod", Texte(t)) => {
                self.astres = match sans_accents(&t).as_str() {
                    "auto" => Astres::Auto,
                    "oui" => Astres::Oui,
                    "non" => Astres::Non,
                    _ => {
                        return Err(format!(
                            "ambiance.astres_du_mod = \"{}\" inconnu (attendu : auto, oui ou non)",
                            court(&t, 30)
                        ));
                    }
                }
            }
            ("vent", "actif", Booleen(b)) => self.vent_actif = b,
            ("vent", "force", Nombre(n)) => self.force_vent = borne(n, FORCE_VENT_MIN, FORCE_VENT_MAX)?,
            ("musique", "actif", Booleen(b)) => self.musique.actif = b,
            ("musique", "volume", Nombre(n)) => self.musique.volume = borne(n, 0.0, 1.0)?,
            ("musique", "sous_terre", Booleen(b)) => self.musique.sous_terre = b,
            ("musique", "nether", Booleen(b)) => self.musique.nether = b,
            ("musique", "end", Booleen(b)) => self.musique.end = b,
            ("musique", "silence_min_s", Nombre(n)) => self.musique.silence_min_s = entier(n, 0, 3600)?,
            ("musique", "silence_max_s", Nombre(n)) => self.musique.silence_max_s = entier(n, 0, 3600)?,
            ("musique", "fondu_s", Nombre(n)) => self.musique.fondu_s = borne(n, 0.0, 30.0)?,
            ("musique", "distance_combat", Nombre(n)) => self.musique.distance_combat = borne(n, 1.0, 128.0)?,
            ("musique", "fin_combat_s", Nombre(n)) => self.musique.fin_combat_s = entier(n, 1, 300)?,
            ("musique", "vent_blizzard_kmh", Nombre(n)) => self.musique.vent_blizzard_kmh = borne(n, 0.0, 200.0)?,
            ("musique", "seuil_grand_froid", Nombre(n)) => self.musique.seuil_grand_froid = borne(n, -60.0, 20.0)?,
            ("musique", "duree_grand_froid_s", Nombre(n)) => self.musique.duree_grand_froid_s = entier(n, 1, 600)?,
            ("musique", "gestes_jardinage", Nombre(n)) => self.musique.gestes_jardinage = entier(n, 1, 50)?,
            ("musique", "fenetre_jardinage_s", Nombre(n)) => self.musique.fenetre_jardinage_s = entier(n, 1, 600)?,
            ("musique", "suite_jardinage_s", Nombre(n)) => self.musique.suite_jardinage_s = entier(n, 1, 600)?,
            ("musique", "buches_bucheronnage", Nombre(n)) => self.musique.buches_bucheronnage = entier(n, 1, 50)?,
            ("musique", "fenetre_bucheronnage_s", Nombre(n)) => self.musique.fenetre_bucheronnage_s = entier(n, 1, 600)?,
            ("musique", "suite_bucheronnage_s", Nombre(n)) => self.musique.suite_bucheronnage_s = entier(n, 1, 600)?,
            ("musique", "rayon_feu_camp", Nombre(n)) => self.musique.rayon_feu_camp = entier(n, 1, 12)?,
            ("musique", "deplacement_veillee_max", Nombre(n)) => {
                self.musique.deplacement_veillee_max = borne(n, 0.1, 20.0)?
            }
            ("musique", "profondeur_grotte", Nombre(n)) => self.musique.profondeur_grotte = entier(n, 6, 200)?,
            ("musique", "aube_debut", Nombre(n)) => self.musique.aube_debut = borne(n, 0.0, 12.0)?,
            ("musique", "aube_fin", Nombre(n)) => self.musique.aube_fin = borne(n, 0.0, 12.0)?,
            ("musique", "crepuscule_debut", Nombre(n)) => self.musique.crepuscule_debut = borne(n, 12.0, 24.0)?,
            ("musique", "crepuscule_fin", Nombre(n)) => self.musique.crepuscule_fin = borne(n, 12.0, 24.0)?,
            ("musique", "distance_balade", Nombre(n)) => self.musique.distance_balade = borne(n, 1.0, 500.0)?,
            ("musique", "fenetre_balade_s", Nombre(n)) => self.musique.fenetre_balade_s = entier(n, 5, 600)?,
            ("musique", cle_sit, Booleen(b)) => match Situation::depuis_cle(cle_sit) {
                Some(s) => self.musique.definir_situation(s, b),
                None => {
                    return Err(format!(
                        "clé « {}.{} » inconnue ou de mauvais type",
                        section,
                        court(cle, 40)
                    ));
                }
            },
            _ => {
                return Err(format!(
                    "clé « {}.{} » inconnue ou de mauvais type",
                    section,
                    court(cle, 40)
                ));
            }
        }
        Ok(())
    }
}

/// Texte écrit quand le fichier manque. Il documente chaque clé (FR / EN).
pub const TEXTE_PAR_DEFAUT: &str = r#"# Realistic Survival — Réglages / Settings.
# FR : relu dès qu'il change ; une ligne illisible ou hors bornes garde la valeur par défaut.
# EN: reloaded on change; unreadable or out-of-range values keep their defaults (logged to console).

[general]
# FR : "accessible" (x0,6, soif et climat non mortels), "moderee" (x1), "exigeante" (x1,4).
#      Règle aussi les écarts du climat (voir [climat]) : accessible x1, moderee x1,2, exigeante x1,4.
# EN: "accessible" (easy, x0.6, thirst and climate non-lethal), "moderee" (normal, x1), "exigeante" (hard, x1.4).
#     Also sets climate swings (see [climat]): accessible x1, moderee x1.2, exigeante x1.4.
difficulte = "moderee"

[modules]
temperature = true    # température du corps / body temperature (cold & heat)
saisons = true        # 4 saisons ; coupé = fin de printemps / 4 seasons; off = perpetual late spring
meteo = true          # pluie, orages, vent, vagues / rain, storms, wind, heat & cold waves
habitat = true        # pièces closes et chaleur / enclosed rooms and indoor temperature
hydratation = true    # jauge de soif et eau / thirst gauge and water sickness
nutrition = true      # 4 groupes d'aliments / 4 food groups (carbs, protein, veg, fat)
cultures = true       # gel, chaleur et ciel sur les cultures / crop frost, heat and open-sky rules
elevage = true        # stress des bêtes et saisons / animal stress and seasonal breeding
ambiance = true       # couleurs de saison (client) / seasonal light & foliage colors (client)
air = true            # qualité de l'air, masque, scaphandre / air quality, mask & diving helmet
conservation = true   # fraîcheur et congélation des vivres / food spoilage and freezing
neige = true          # neige au sol sous 0 °C / snow accumulation below 0 °C and melting
feuilles = true       # feuilles mortes d'automne au sol / autumn leaf litter on the ground
jour_saisons = true   # vraie durée du jour (latitude 46°), soleil bas l'hiver ; avant retrait du mod : /time rate 1
                      # real day length (46° latitude), low winter sun; before removing the mod, run: /time rate 1

[saisons]
jours_par_saison = 28         # jours par saison (1 à 10000) / days per season (1..10000), 4 seasons per year
amplitude_jour = 100          # % (0..100) d'écart à 12 h : 100 = vrai jour (été 15h45, hiver 8h38) ; 0 = 12 h
                              # % (0..100) of seasonal day-length swing: 100 = real day (summer 15h45, winter 8h38), 0 = always 12h

[corps]
confort_bas = 15.0            # confort ressenti bas (°C) / lower felt-temperature comfort bound (°C)
confort_haut = 26.0           # confort ressenti haut (°C) / upper felt-temperature comfort bound (°C)
k_base = 0.004                # vitesse de suivi du corps (0.0001..0.5) / body temperature response rate
acclimatation_max = 4.0       # décalage maximal d'acclimatation (°C) / max acclimatization shift (°C)
# Seuils du corps (°C, 20..45, croissants) / Body temperature thresholds (°C, 20..45, ascending):
seuil_mort_froid = 28.0       # dégâts mortels de froid / deadly cold damage below
seuil_hypothermie_severe = 32.0
seuil_hypothermie = 35.0
seuil_frissons = 36.5         # frissons en dessous / shivering below
seuil_chaud = 37.5
seuil_hyperthermie = 38.0     # plus de sprint au-dessus / no sprinting above
seuil_coup_de_chaleur = 39.5  # coup de chaleur / heatstroke
seuil_mort_chaud = 41.0       # dégâts mortels de chaleur / deadly heat damage above

[climat]
altitude_mer = 63             # niveau Y de la mer / sea level Y
blocs_par_degre = 15          # -1 °C tous les N blocs au-dessus / -1 °C every N blocks above sea level
temperature_cave = 12.0       # °C en grotte (+1 °C / 8 blocs sous Y 0, max 30 °C) / cave °C (+1 °C per 8 blocks below Y 0, max 30 °C)
temperature_nether = 60.0     # °C dans le Nether / Nether °C
temperature_end = -10.0       # °C dans l'End / End °C
# FR : écarts du climat autour de la moyenne du biome ("auto" suit la difficulté, ou nombre 0.5..2.0).
# EN: climate swings around each biome's annual mean ("auto" follows difficulty, or number 0.5..2.0).
amplitude_saisons = "auto"    # écart des saisons / seasonal swing multiplier
amplitude_jour_nuit = "auto"  # écart jour/nuit / day-night swing multiplier
hiver_tempere = "franc"       # "franc" (-12 °C, neige en forêt) ou "doux" (-7 °C) / "franc" (cold) or "doux" (mild)

[biomes]
# FR : surcharge de moyenne annuelle (°C) par biome (512 max). Exemple :
# EN: per-biome annual mean override (°C, up to 512 entries). Example:
# "minecraft:cherry_grove" = 14.0

[habitat]
# FR : "thermique" (simulation bloc par bloc) ou "simple" (calcul léger par pièce close).
# EN: "thermique" (block-by-block heat simulation) or "simple" (lightweight room estimate).
modele = "thermique"
rayonnement_interieur = 0.5   # part (0..1) du rayonnement d'un feu en pièce / indoor fire radiation share (0..1)
reserve_glace = 1.0           # facteur durée de la glace et gel des mares (0.001..100) / ice melt & freeze multiplier

[hydratation]
secondes_par_point = 180      # 1 point de soif (sur 20) toutes les N s au repos / seconds per thirst point at rest
chance_contamination = 0.30   # risque (0..1) de maladie sur eau de lac / sickness risk (0..1) from lake water

[nutrition]
secondes_par_point = 300      # 1 point (sur 100) perdu toutes les N s / seconds per nutrition point lost

[ambiance]
intensite = 0.7               # force des couleurs de saison (0..1) / seasonal tint strength (0..1)
feuillus = true               # couleurs d'automne/hiver des feuillus / autumn & winter deciduous foliage colors
sons = false                  # sons d'ambiance (réservé) / ambient sound effects (reserved)
# FR : soleil/lune/étoiles du mod : "auto" (sans shader), "oui" (toujours), "non" (ciel vanilla).
# EN: custom sun/moon/stars: "auto" (when no shader pack), "oui" (always), "non" (vanilla sky).
astres_du_mod = "auto"

[vent]
# FR : en tempête (90..200 km/h), pousse à découvert (et blesse dès 150 km/h) ; /survie meteo l'annonce.
# EN: during windstorms (90..200 km/h), pushes players in the open (and hurts above 150 km/h); see /survie meteo.
actif = true                  # false : coupe la poussée du vent / false: disables wind push
force = 1.0                   # multiplicateur de poussée (0..2) / push strength multiplier (0..2)

[musique]
# FR : musique d'ambiance en partie (client ; suit aussi [modules] ambiance).
# EN: situational in-game music (client-side; also follows [modules] ambiance).
actif = true                  # false : coupe la musique du mod / false: disables mod music
volume = 1.0                  # volume propre au mod (0..1) / mod music volume (0..1)
sous_terre = true             # true : grotte seule sous terre ; false : silence / true: cave only; false: silent
nether = false                # false : silence ; true : dangers seuls / false: silent; true: danger tracks only
end = false                   # false : silence ; true : dangers seuls / false: silent; true: danger tracks only

# Silences entre morceaux d'ambiance (s) et fondus (s) / Silence between ambient tracks (s) and crossfades (s):
silence_min_s = 60            # entier 0..3600 / min silence seconds (0..3600)
silence_max_s = 180           # entier 0..3600 (>= silence_min_s) / max silence seconds
fondu_s = 3.0                 # 0..30 : fondu entrée/sortie (s) / fade duration in seconds (0..30)

# Seuils des déclencheurs / Trigger thresholds:
distance_combat = 16.0        # 1..128 : portée monstre hostile (blocs) / hostile mob range (blocks)
fin_combat_s = 10             # 1..300 : fin de combat (s) / seconds before combat ends
vent_blizzard_kmh = 35.0      # 0..200 : vent minimal blizzard (km/h) / min blizzard wind speed (km/h)
seuil_grand_froid = -10.0     # -60..20 : ressenti grand froid (°C) / bitter cold felt-temp threshold (°C)
duree_grand_froid_s = 30      # 1..600 : durée grand froid (s) / bitter cold delay (s)
gestes_jardinage = 2          # 1..50 : gestes de culture / farming actions threshold
fenetre_jardinage_s = 30      # 1..600 : fenêtre jardinage (s) / farming window (s)
suite_jardinage_s = 60        # 1..600 : poursuite jardinage (s) / farming linger (s)
buches_bucheronnage = 2       # 1..50 : bûches coupées / logs chopped threshold
fenetre_bucheronnage_s = 30   # 1..600 : fenêtre bûcheronnage (s) / woodcutting window (s)
suite_bucheronnage_s = 60     # 1..600 : poursuite bûcheronnage (s) / woodcutting linger (s)
rayon_feu_camp = 6            # 1..12 : rayon feu de camp (blocs) / campfire radius (blocks)
deplacement_veillee_max = 2.0 # 0.1..20 : déplacement max veillée (blocs/5 s) / max movement by campfire (blocks/5 s)
profondeur_grotte = 16        # 6..200 : profondeur grotte (blocs) / cave depth below surface (blocks)
aube_debut = 5.5              # 0..12 : début aube (h décimales) / dawn start (decimal hours)
aube_fin = 7.5                # 0..12 (> aube_debut) : fin aube / dawn end
crepuscule_debut = 17.5       # 12..24 : début crépuscule / dusk start
crepuscule_fin = 19.5         # 12..24 (> crepuscule_debut) : fin crépuscule / dusk end
distance_balade = 30.0        # 1..500 : distance balade (blocs) / wandering distance (blocks)
fenetre_balade_s = 60         # 5..600 : fenêtre balade (s) / wandering window (s)

# Interrupteur par situation / Per-situation toggles (highest to lowest priority):
mort = true                   # death
hypothermie = true            # hypothermia
hyperthermie = true           # hyperthermia
combat = true                 # combat
apres_combat = true           # after combat
blizzard = true               # blizzard
grand_froid = true            # bitter cold
pays_chauds = true            # hot lands
jardinage = true              # farming
bucheronnage = true           # woodcutting
veillee_au_feu = true         # campfire night
grotte = true                 # cave
aube = true                   # dawn
crepuscule = true             # dusk
nuit_dehors = true            # night outdoors
balade = true                 # wandering
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_texte_par_defaut_redonne_les_valeurs_par_defaut() {
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty(), "{refus:?}");
        let d = Reglages::default();
        assert_eq!(r.jours_par_saison, d.jours_par_saison);
        assert_eq!(r.modele_habitat, d.modele_habitat);
        assert_eq!(r.rayonnement_interieur, d.rayonnement_interieur);
        assert_eq!(r.k_base, d.k_base);
        assert_eq!(r.difficulte, Difficulte::Moderee);
    }

    #[test]
    fn le_module_conservation_se_coupe() {
        assert!(Reglages::default().modules.conservation);
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty() && r.modules.conservation, "{refus:?}");
        let (r, refus) = Reglages::depuis_texte("[modules]\nconservation = false\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.modules.conservation && r.modules.air);
    }

    #[test]
    fn le_module_jour_saisons_se_coupe_et_suit_les_saisons() {
        let r = Reglages::default();
        assert!(r.modules.jour_saisons && r.modules.jour_des_saisons());
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty() && r.modules.jour_des_saisons(), "{refus:?}");
        let (r, refus) = Reglages::depuis_texte("[modules]\njour_saisons = false\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.modules.jour_des_saisons() && r.modules.saisons);
        let (r, _) = Reglages::depuis_texte("[modules]\nsaisons = false\n");
        assert!(r.modules.jour_saisons && !r.modules.jour_des_saisons());
        assert_eq!(r.amplitude_jour, 1.0);
        let (r, refus) = Reglages::depuis_texte("[saisons]\namplitude_jour = 50\n[ambiance]\nastres_du_mod = \"non\"\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!((r.amplitude_jour - 0.5).abs() < 1e-6 && r.astres == Astres::Non);
        let (r, refus) = Reglages::depuis_texte("[saisons]\namplitude_jour = 150\n[ambiance]\nastres_du_mod = \"peut-être\"\n");
        assert_eq!(refus.len(), 2, "{refus:?}");
        assert!(r.amplitude_jour == 1.0 && r.astres == Astres::Auto);
        // L'ancienne clé se lit sans plainte.
        let (_, refus) = Reglages::depuis_texte("[ambiance]\nduree_jour_apparente = false\n");
        assert!(refus.is_empty(), "{refus:?}");
    }

    #[test]
    fn les_modules_neige_et_feuilles_se_coupent_separement() {
        let r = Reglages::default();
        assert!(r.modules.neige && r.modules.feuilles);
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty() && r.modules.neige && r.modules.feuilles, "{refus:?}");
        let (r, refus) = Reglages::depuis_texte("[modules]\nneige = false\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.modules.neige && r.modules.feuilles);
        let (r, refus) = Reglages::depuis_texte("[modules]\nfeuilles = false\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(r.modules.neige && !r.modules.feuilles);
    }

    #[test]
    fn le_module_air_se_coupe() {
        assert!(Reglages::default().modules.air);
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty() && r.modules.air, "{refus:?}");
        let (r, refus) = Reglages::depuis_texte("[modules]\nair = false\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.modules.air && r.modules.temperature);
    }

    #[test]
    fn une_valeur_illisible_garde_le_defaut_et_se_signale() {
        let (r, refus) =
            Reglages::depuis_texte("[corps]\nk_base = beaucoup\nconfort_bas = 12 # froid\n");
        assert_eq!(r.k_base, 0.004);
        assert_eq!(r.confort_bas, 12.0);
        assert_eq!(refus.len(), 1);
    }

    #[test]
    fn l_habitat_se_regle_et_les_erreurs_disent_quoi_faire() {
        let (r, refus) =
            Reglages::depuis_texte("[habitat]\nmodele = \"Simple\"\nrayonnement_interieur = 0.8\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.modele_habitat, ModeleHabitat::Simple);
        assert_eq!(r.rayonnement_interieur, 0.8);
        let (r, refus) = Reglages::depuis_texte("[habitat]\nreserve_glace = 2.5\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.reserve_glace, 2.5);
        let (r, refus) =
            Reglages::depuis_texte("[habitat]\nmodele = thermique\nrayonnement_interieur = 0,5\n");
        assert_eq!(r.rayonnement_interieur, 0.5);
        assert!(refus[0].contains("entre guillemets"), "{refus:?}");
        assert!(refus[1].contains("avec un point (0.5)"), "{refus:?}");
        let (_, refus) = Reglages::depuis_texte("[habitat]\nmodele = \"voxel\"\n");
        assert!(refus[0].contains("thermique ou simple"), "{refus:?}");
    }

    #[test]
    fn les_surcharges_de_biome_se_lisent() {
        let (r, refus) = Reglages::depuis_texte("[biomes]\n\"minecraft:cherry_grove\" = 14\n");
        assert!(refus.is_empty());
        assert_eq!(r.biomes.get("minecraft:cherry_grove"), Some(&14.0));
    }

    #[test]
    fn une_valeur_hors_bornes_est_refusee() {
        let (r, refus) = Reglages::depuis_texte("[hydratation]\nchance_contamination = 3\n");
        assert_eq!(r.chance_contamination, 0.30);
        assert_eq!(refus.len(), 1);
        assert!(refus[0].contains("de 0 à 1"), "{refus:?}");
    }

    #[test]
    fn la_difficulte_accepte_les_accents_et_les_majuscules() {
        let (r, refus) = Reglages::depuis_texte("[general]\ndifficulte = \"Modérée\"\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.difficulte, Difficulte::Moderee);
        let (r, _) = Reglages::depuis_texte("[general]\ndifficulte = 'EXIGEANTE'\n");
        assert_eq!(r.difficulte, Difficulte::Exigeante);
    }

    #[test]
    fn des_seuils_dans_le_desordre_reviennent_aux_defauts() {
        let (r, refus) =
            Reglages::depuis_texte("[corps]\nseuil_hypothermie = 37.0\nconfort_bas = 30\n");
        let d = Reglages::default();
        assert_eq!(r.seuil_hypothermie, d.seuil_hypothermie);
        assert_eq!(r.confort_bas, d.confort_bas);
        assert_eq!(refus.len(), 2, "{refus:?}");
    }

    #[test]
    fn les_biomes_s_ecrivent_comme_des_identifiants() {
        let (r, refus) = Reglages::depuis_texte(
            "[biomes]\n'mymod:glacier' = -20\nMinecraft:Plains = 10\n\"minecraft:desert\" = 120\n",
        );
        assert_eq!(r.biomes.get("mymod:glacier"), Some(&-20.0));
        assert_eq!(r.biomes.len(), 1);
        assert_eq!(refus.len(), 2, "{refus:?}");
    }

    #[test]
    fn une_annee_demesuree_est_refusee() {
        let (r, refus) = Reglages::depuis_texte("[saisons]\njours_par_saison = 1e12\n");
        assert_eq!(r.jours_par_saison, Reglages::default().jours_par_saison);
        assert_eq!(refus.len(), 1);
    }

    #[test]
    fn un_biome_sans_espace_de_noms_dit_comment_l_ecrire() {
        let (r, refus) = Reglages::depuis_texte("[biomes]\nforest = 12\n");
        assert!(r.biomes.is_empty());
        assert_eq!(refus.len(), 1);
        assert!(refus[0].contains("minecraft:forest"), "{refus:?}");
    }

    #[test]
    fn un_fichier_trop_long_est_signale() {
        let texte = "# rien\n".repeat(2001);
        let (_, refus) = Reglages::depuis_texte(&texte);
        assert!(refus.iter().any(|l| l.contains("2000 lignes")), "{refus:?}");
        let (_, refus) = Reglages::depuis_texte(&"# rien\n".repeat(2000));
        assert!(refus.is_empty(), "{refus:?}");
    }

    #[test]
    fn un_diese_entre_apostrophes_n_est_pas_un_commentaire() {
        assert_eq!(sans_commentaire("cle = 'a#b' # note"), "cle = 'a#b' ");
        assert_eq!(sans_commentaire("cle = \"l'a#b\" # note"), "cle = \"l'a#b\" ");
        let (r, refus) = Reglages::depuis_texte("[general]\ndifficulte = 'exigeante' # 'dur'\n");
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.difficulte, Difficulte::Exigeante);
    }

    #[test]
    fn les_amplitudes_du_climat_suivent_la_difficulte_sauf_reglage() {
        let r = Reglages::default();
        assert_eq!((r.amplitude_saisons, r.amplitude_jour_nuit), (None, None));
        assert_eq!(r.amplitudes_climat(), (1.2, 1.2), "normale (moderee) : x1,2");
        let facile = Reglages { difficulte: Difficulte::Accessible, ..Reglages::default() };
        assert_eq!(facile.amplitudes_climat(), (1.0, 1.0), "facile : les normales réelles");
        let dur = Reglages { difficulte: Difficulte::Exigeante, ..Reglages::default() };
        assert_eq!(dur.amplitudes_climat(), (1.4, 1.4));
        assert_eq!(Reglages::aux_normales().amplitudes_climat(), (1.0, 1.0));
        // Le texte par défaut garde « auto ».
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!((r.amplitude_saisons, r.amplitude_jour_nuit), (None, None));
        // Un nombre remplace la difficulté, l'un sans l'autre.
        let (r, refus) = Reglages::depuis_texte(
            "[general]\ndifficulte = \"exigeante\"\n[climat]\namplitude_saisons = 1.8\namplitude_jour_nuit = 'Auto'\n",
        );
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.amplitudes_climat(), (1.8, 1.4));
        // Un réglage à la main : l'origine n'est plus la difficulté.
        assert_eq!(r.origine_climat(), None);
        assert_eq!(Reglages::default().origine_climat(), Some(Difficulte::Moderee));
        // Hors bornes, texte inconnu ou auto sans guillemets : refusés, « auto » gardé.
        let (r, refus) = Reglages::depuis_texte(
            "[climat]\namplitude_saisons = 4\namplitude_jour_nuit = \"fort\"\namplitude_saisons = auto\n",
        );
        assert_eq!(refus.len(), 3, "{refus:?}");
        assert!(refus[0].contains("de 0.5 à 2"), "{refus:?}");
        assert!(refus[1].contains("\"auto\""), "{refus:?}");
        assert!(refus[2].contains("entre guillemets"), "{refus:?}");
        assert_eq!(r.amplitudes_climat(), (1.2, 1.2));
        // Une valeur posée à la main hors bornes ou non finie ne passe pas.
        let r = Reglages { amplitude_saisons: Some(f32::NAN), amplitude_jour_nuit: Some(9.0), ..Reglages::default() };
        assert_eq!(r.amplitudes_climat(), (1.2, 2.0));
        // 2,5 dépasse la borne de 2 (revue S5) : refusé à la lecture.
        let (_, refus) = Reglages::depuis_texte("[climat]\namplitude_jour_nuit = 2.5\n");
        assert_eq!(refus.len(), 1, "{refus:?}");
    }

    #[test]
    fn des_seuils_egaux_sont_refuses() {
        let (r, refus) = Reglages::depuis_texte("[corps]\nseuil_chaud = 38.0\n");
        assert_eq!(r.seuil_chaud, Reglages::default().seuil_chaud);
        assert_eq!(refus.len(), 1, "{refus:?}");
    }

    #[test]
    fn les_reglages_de_musique_se_lisent_et_se_verifient() {
        let (r, refus) = Reglages::depuis_texte(TEXTE_PAR_DEFAUT);
        assert!(refus.is_empty(), "{refus:?}");
        assert_eq!(r.musique, ReglagesMusique::default());

        let (r, refus) = Reglages::depuis_texte(
            "[musique]\nactif = false\nvolume = 0.6\nsous_terre = false\nnether = true\n\
             silence_min_s = 30\nsilence_max_s = 90\nfondu_s = 2.5\ndistance_combat = 24\n\
             jardinage = false\ngrotte = false\n",
        );
        assert!(refus.is_empty(), "{refus:?}");
        assert!(!r.musique.actif);
        assert!((r.musique.volume - 0.6).abs() < 1e-6);
        assert!(!r.musique.sous_terre && r.musique.nether && !r.musique.end);
        assert_eq!((r.musique.silence_min_s, r.musique.silence_max_s), (30, 90));
        assert!(!r.musique.situation_active(Situation::Jardinage));
        assert!(!r.musique.situation_active(Situation::Grotte));
        assert!(r.musique.situation_active(Situation::Combat));

        // Bornes et ordre incohérents refusés.
        let (r, refus) = Reglages::depuis_texte(
            "[musique]\nvolume = 2.0\nsilence_min_s = 200\nsilence_max_s = 100\n\
             aube_debut = 8.0\naube_fin = 6.0\ncrepuscule_debut = 20.0\ncrepuscule_fin = 18.0\n",
        );
        assert_eq!(refus.len(), 4, "{refus:?}");
        assert_eq!(r.musique.volume, 1.0);
        assert_eq!((r.musique.silence_min_s, r.musique.silence_max_s), (60, 180));
        assert_eq!((r.musique.aube_debut, r.musique.aube_fin), (5.5, 7.5));
        assert_eq!((r.musique.crepuscule_debut, r.musique.crepuscule_fin), (17.5, 19.5));
    }
}
