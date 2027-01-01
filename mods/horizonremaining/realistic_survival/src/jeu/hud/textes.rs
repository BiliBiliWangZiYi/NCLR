//! Ce que disent les cartes de détail (touche H) et les pages du carnet, à partir de l'état du
//! joueur. Les phrases générales viennent de la maquette (`scene_inventaire` de `hud.py`), leurs
//! chiffres des réglages et des constantes du domaine ; les conseils sont ceux que le mod dit déjà
//! (`serveur::conseil_corps`, `conseil_eau`, `conseils_nutrition`, messages des stades de la
//! maladie). Aucune règle ici : on lit `domaine`.
//!
//! Tout se lit dans la langue du joueur (`langue::Langue`, revue E12) : cartes (touche H),
//! médaillon, pages du carnet et conseils. Le texte n'existe que dans les fichiers de langue ;
//! l'apport d'un aliment (infobulle) est une clé que le jeu du joueur traduit.

use crate::domaine::corps::{self, EtatCorps};
use crate::domaine::cultures;
use crate::domaine::hydratation;
use crate::domaine::maladie::SEUIL_MANQUE;
use crate::domaine::nutrition::{self, GROUPES};
use crate::domaine::reglages::Reglages;
use crate::domaine::saisons::{Date, Saison};
use crate::jeu::eau;
use crate::jeu::etat::EtatJoueur;
use crate::jeu::format;
use crate::jeu::langue::{self, Langue};
use crate::jeu::serveur;

use super::glyphes::{self, Glyphe};
use super::places::{self, CielVu, Danger, Marque, Tendance};

/// « hiver » → « Hiver ».
pub fn majuscule(texte: &str) -> String {
    let mut c = texte.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Le nom d'une saison dans la langue : « hiver », « winter ».
fn nom_saison(l: &Langue, s: Saison) -> String {
    l.texte(&langue::cle_saison("saison_", s))
}

/// Un pourcentage d'un facteur : 1,3 → « 30 », 0,2 → « 20 ».
fn pourcent_de(facteur: f32) -> String {
    format::decimal((facteur * 100.0).abs(), 0)
}

/// Teinte d'une ligne de carte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ton {
    Normal,
    Froid,
    Chaud,
    Carence,
}

impl Ton {
    pub fn couleur(self) -> u32 {
        match self {
            Ton::Normal => glyphes::PARCHEMIN,
            Ton::Froid => glyphes::GIVRE,
            Ton::Chaud => glyphes::BRAISE_CLAIRE,
            Ton::Carence => glyphes::CARENCE,
        }
    }

    /// Une ligne qui alerte s'écrit en gras.
    pub fn gras(self) -> bool {
        self != Ton::Normal
    }
}

/// Une carte de détail : un titre et ses lignes.
#[derive(Clone, Debug, PartialEq)]
pub struct Carte {
    pub titre: String,
    pub lignes: Vec<(String, Ton)>,
}

/// « 36,9 °C » en français, « 36.9 °C » en anglais.
fn degres_dans(l: &Langue, t: f32, chiffres: usize) -> String {
    format!("{} °C", l.nombre(t, chiffres))
}

/// « Vent 42 km/h » : le vent que le HUD montre, tempête comprise (`places::vent_vu`).
fn vent(l: &Langue, e: &EtatJoueur) -> String {
    dire_le_vent(l, places::vent_vu(e))
}

/// « Vent 42 km/h » : le vent du ressenti (`EtatJoueur::vent`, tempête comprise), cause du froid ou,
/// au-delà de 37 °C, de la chaleur.
fn vent_qui_compte(l: &Langue, e: &EtatJoueur) -> String {
    dire_le_vent(l, e.vent)
}

/// « Vent 42 km/h », « Tempête 182 km/h » à partir du vent qui pousse (quatrième passe).
fn dire_le_vent(l: &Langue, kmh: f32) -> String {
    majuscule(&le_vent(l, kmh))
}

/// « vent 42 km/h », « tempête 182 km/h », sans majuscule (ligne du lieu de la carte).
fn le_vent(l: &Langue, kmh: f32) -> String {
    l.remplir(cle_du_vent(kmh), &[&l.nombre(kmh, 0)])
}

/// « Tempête » au-dessus de 90 km/h seulement : le vent du jour plafonne à 90 (`meteo::vent`, en
/// altitude), il ne se dit donc jamais tempête (revue E1).
fn cle_du_vent(kmh: f32) -> &'static str {
    use crate::domaine::vent::{BLESSE_DES_KMH, SEUIL_KMH};
    if kmh >= BLESSE_DES_KMH {
        // Elle blesse à découvert : dit sur la carte (revue E8).
        "hud_vent_dangereux"
    } else if kmh > SEUIL_KMH {
        "hud_vent_tempete"
    } else {
        "hud_vent"
    }
}

/// Un nombre sans ses décimales nulles : « 36,5 », « 35 » (« 36.5 » en anglais).
fn sans_zero(l: &Langue, v: f32, chiffres: usize) -> String {
    let rond = format::decimal(v, chiffres).split_once(',').is_none_or(|(_, d)| d.bytes().all(|b| b == b'0'));
    l.nombre(v, if rond { 0 } else { chiffres })
}

/// Un seuil : « 36,5 °C », « 35 °C ».
fn seuil(l: &Langue, t: f32) -> String {
    format!("{} °C", sans_zero(l, t, 1))
}

/// La fièvre, quand elle se lit dans le corps (`maladie::mot_de_fievre`, G-E4).
pub fn fievre(e: &EtatJoueur, r: &Reglages) -> Option<&'static str> {
    if !r.modules.hydratation {
        return None;
    }
    crate::domaine::maladie::mot_de_fievre(e.t_corps, e.maladie.symptomes(0).fievre)
}

fn ton_du_danger(danger: Option<Danger>) -> Ton {
    match danger {
        Some(Danger::Froid) => Ton::Froid,
        Some(Danger::Chaud) => Ton::Chaud,
        None => Ton::Normal,
    }
}

pub fn carte_temperature(
    e: &EtatJoueur,
    r: &Reglages,
    danger: Option<Danger>,
    tendance: Option<Tendance>,
    l: &Langue,
) -> Carte {
    let pente = match tendance {
        Some(Tendance::Hausse) => l.texte("hud_en_hausse"),
        Some(Tendance::Baisse) => l.texte("hud_en_baisse"),
        None => String::new(),
    };
    let etat = e.etat_corps(r);
    let nom = if etat == EtatCorps::Normal { String::new() } else { format!(" · {}", l.texte(langue::cle_corps(etat))) };
    let corps = l.remplir("hud_corps", &[&degres_dans(l, e.t_corps, 1)]);
    let mut lignes = vec![(format!("{corps}{nom}{pente}"), ton_du_danger(danger))];
    if r.modules.hydratation
        && let Some(f) = langue::cle_fievre(e.t_corps, e.maladie.symptomes(0).fievre)
    {
        lignes.push((majuscule(&l.texte(f)), Ton::Chaud));
    }
    let air = if !e.abri && (e.t_res - e.t_amb).abs() >= 1.0 {
        l.remplir("hud_air", &[&degres_dans(l, e.t_amb, 0)])
    } else {
        String::new()
    };
    let ressenti = l.remplir("hud_ressenti", &[&degres_dans(l, e.t_res, 0)]);
    lignes.push((format!("{ressenti}{air}"), Ton::Normal));
    let mut lieu = vec![match (e.abri, e.t_interieur.is_finite()) {
        (true, true) => l.remplir("hud_abri_a", &[&degres_dans(l, e.t_interieur, 0)]),
        (true, false) => l.texte("hud_abri"),
        _ => l.texte("hud_sans_abri"),
    }];
    if places::vent_compte(e) {
        lieu.push(le_vent(l, e.vent));
    }
    lieu.push(if e.mouillure > places::SEUIL_MOUILLE {
        l.remplir("hud_mouille", &[&l.nombre(e.mouillure * 100.0, 0)])
    } else {
        l.texte("hud_sec")
    });
    lignes.push((majuscule(&lieu.join(" · ")), Ton::Normal));
    Carte { titre: l.texte("hud_temperature"), lignes }
}

/// L'eau en points : « 9 sur 20 », seule notation (HUD, carnet, `/survie`).
pub fn eau_sur_20(e: &EtatJoueur, l: &Langue) -> String {
    l.remplir("hud_sur_20", &[&hydratation::points(e.soif.niveau).to_string()])
}

/// L'action de l'eau, entière (carte) : le conseil du mod, sinon celui du stade de la maladie.
fn action_eau(e: &EtatJoueur, r: &Reglages, l: &Langue) -> Option<String> {
    serveur::conseil_eau(e, r).map(|a| a.texte(l)).or_else(|| conseil_du_stade(e, l))
}

/// Le conseil du stade de la maladie, quand elle s'est déclarée.
fn conseil_du_stade(e: &EtatJoueur, l: &Langue) -> Option<String> {
    langue::cle_message_stade(e.maladie.stade()).map(|c| l.texte(c))
}

/// « Malade : nausées », avec sa cause quand elle vient d'un aliment avarié (E17 du lot E).
fn malade(e: &EtatJoueur, stade: crate::domaine::maladie::Stade, l: &Langue) -> String {
    let nom = l.texte(langue::cle_stade(stade));
    l.remplir(if e.maladie.avarie { "hud_malade_avarie" } else { "hud_malade" }, &[&nom])
}

/// La dernière ligne : l'action (`serveur::conseil_eau`, sinon le conseil du stade de la maladie).
pub fn carte_soif(e: &EtatJoueur, r: &Reglages, l: &Langue) -> Carte {
    let mut lignes = vec![(l.remplir("hud_eau", &[&eau_sur_20(e, l)]), Ton::Normal)];
    let stade = e.maladie.stade();
    if places::stade_germe(stade).is_some() {
        lignes.push((malade(e, stade, l), Ton::Normal));
    }
    if let Some(a) = action_eau(e, r, l) {
        lignes.push((a, Ton::Carence));
    }
    Carte { titre: l.texte("hud_soif"), lignes }
}

/// Une ligne de la carte Nutrition : « Glucides 55 % », « ! Protéines 26 % : bientôt en manque »,
/// « ! Glucides 12 % : en manque », « Végétaux 26 % : pas de cœur doré ».
pub fn ligne_nutrition(groupe: usize, v: f32, l: &Langue) -> (String, Ton) {
    let v = if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 };
    let nom = majuscule(&l.texte(langue::CLES_GROUPES[groupe.min(GROUPES.len() - 1)]));
    let pourcent = l.nombre(v, 0);
    let (cle, ton) = match places::tige(v, 9.0, groupe).1 {
        Marque::Pleine => ("hud_nutri_plein", Ton::Normal),
        Marque::Creuse => ("hud_nutri_creux", Ton::Normal),
        Marque::Alerte if nutrition::malus(v) > 0 => ("hud_nutri_manque", Ton::Carence),
        Marque::Alerte => ("hud_nutri_bientot", Ton::Carence),
    };
    (l.remplir(cle, &[&nom, &pourcent]), ton)
}

pub fn carte_nutrition(e: &EtatJoueur, l: &Langue) -> Carte {
    let lignes = e.nutrition.jauges.iter().enumerate().map(|(g, v)| ligne_nutrition(g, *v, l)).collect();
    Carte { titre: l.texte("hud_nutrition"), lignes }
}

/// Jours qui restent dans la saison après celui-ci.
pub fn jours_restants(d: &Date) -> u32 {
    d.jours_par_saison.saturating_sub(d.jour_saison + 1)
}

/// « Encore 8 jours », « Encore 1 jour », « Dernier jour ».
fn encore(d: &Date, l: &Langue) -> String {
    match jours_restants(d) {
        0 => l.texte("hud_dernier_jour"),
        1 => l.texte("hud_encore_un"),
        n => l.remplir("hud_encore", &[&n.to_string()]),
    }
}

/// « Ciel : nuit claire ».
fn ligne_ciel(l: &Langue, c: CielVu) -> String {
    l.remplir("hud_ciel", &[&l.texte(c.cle())])
}

/// `ciel` : ce que le joueur voit, `None` dans le Nether, l'End ou sous terre (ni ciel ni vent).
pub fn carte_saison(e: &EtatJoueur, d: &Date, ciel: Option<CielVu>, l: &Langue) -> Carte {
    let mut lignes = Vec::new();
    if let Some(c) = ciel {
        lignes.push((ligne_ciel(l, c), Ton::Normal));
        if places::vent_se_voit(e) {
            lignes.push((vent(l, e), Ton::Normal));
        }
    }
    // « Dernier jour de l'hiver », « Encore 8 jours de printemps ».
    let de = if jours_restants(d) == 0 { "saison_du_" } else { "saison_de_" };
    lignes.push((format!("{} {}", encore(d, l), l.texte(&langue::cle_saison(de, d.saison))), Ton::Normal));
    let (jour, jours) = ((d.jour_saison + 1).to_string(), d.jours_par_saison.to_string());
    Carte { titre: l.remplir("hud_saison_titre", &[&majuscule(&nom_saison(l, d.saison)), &jour, &jours]), lignes }
}

/// Les lignes du médaillon : la date, puis le vent quand il compte et qu'on voit le ciel (en givre).
pub fn lignes_medaillon(e: &EtatJoueur, d: &Date, ciel_visible: bool, l: &Langue) -> Vec<(String, u32)> {
    let jour = (d.jour_saison + 1).to_string();
    let mut v = vec![(l.remplir("hud_medaillon", &[&majuscule(&nom_saison(l, d.saison)), &jour]), glyphes::PARCHEMIN)];
    if ciel_visible && places::vent_se_voit(e) {
        // En givre ; en braise quand il réchauffe (revue d'ergonomie du vent brûlant).
        let couleur = if places::vent_brule(e) { glyphes::BRAISE_CLAIRE } else { glyphes::GIVRE };
        v.push((vent(l, e), couleur));
    }
    v
}

// ---------------------------------------------------------------- carnet

/// Les quatre onglets du carnet, dans l'ordre du bord droit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onglet {
    Corps,
    Eau,
    Nutrition,
    Saison,
}

impl Onglet {
    pub const TOUS: [Onglet; 4] = [Onglet::Corps, Onglet::Eau, Onglet::Nutrition, Onglet::Saison];

    /// La clé du titre de l'onglet.
    pub fn cle(self) -> &'static str {
        match self {
            Onglet::Corps => "onglet_corps",
            Onglet::Eau => "onglet_eau",
            Onglet::Nutrition => "onglet_nutrition",
            Onglet::Saison => "onglet_saison",
        }
    }

    /// Le titre de l'onglet : « Eau et maladie », « Water and sickness ».
    pub fn titre(self, l: &Langue) -> String {
        l.texte(self.cle())
    }

    pub fn glyphe(self) -> Glyphe {
        match self {
            Onglet::Corps => glyphes::THERMO,
            Onglet::Eau => glyphes::GOUTTE,
            Onglet::Nutrition => glyphes::NUTRI[0],
            Onglet::Saison => glyphes::SAISON7,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn depuis(i: u8) -> Onglet {
        Onglet::TOUS[(i as usize).min(3)]
    }

    /// L'onglet a-t-il un module actif à montrer ?
    pub fn actif(self, r: &Reglages) -> bool {
        let m = &r.modules;
        match self {
            Onglet::Corps => m.temperature,
            Onglet::Eau => m.hydratation,
            Onglet::Nutrition => m.nutrition,
            Onglet::Saison => m.saisons || m.meteo,
        }
    }

    /// Les onglets des modules actifs, dans l'ordre du bord.
    pub fn actifs(r: &Reglages) -> Vec<Onglet> {
        Onglet::TOUS.into_iter().filter(|o| o.actif(r)).collect()
    }
}

/// Un morceau de page, sous l'en-tête : texte (coupé à la largeur), glyphes dans leurs creux,
/// espace, action en gras derrière sa flèche.
#[derive(Clone, Debug, PartialEq)]
pub enum Bloc {
    Texte(String),
    Glyphes(Vec<(Glyphe, String)>),
    Espace(f32),
    Action(String),
}

/// Une page du carnet : ce qui dit l'état du joueur, les règles générales (retirées depuis la fin
/// quand la place manque), et les actions, qui restent toujours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub blocs: Vec<Bloc>,
    pub regles: Vec<Bloc>,
    pub actions: Vec<String>,
}

impl Page {
    /// Tous les blocs, dans l'ordre de la page.
    pub fn tous(&self) -> impl Iterator<Item = Bloc> + '_ {
        self.blocs
            .iter()
            .cloned()
            .chain(self.regles.iter().cloned())
            .chain(self.actions.iter().map(|a| Bloc::Action(a.clone())))
    }
}

fn glyphe_cause(c: places::Cause, e: &EtatJoueur, l: &Langue) -> (Glyphe, String) {
    let texte = match c {
        places::Cause::Vent | places::Cause::VentBrulant => vent_qui_compte(l, e),
        places::Cause::Mouille => l.remplir("page_mouille", &[&l.nombre(e.mouillure * 100.0, 0)]),
        places::Cause::Abri if e.t_interieur.is_finite() => {
            majuscule(&l.remplir("hud_abri_a", &[&degres_dans(l, e.t_interieur, 0)]))
        }
        places::Cause::Abri => majuscule(&l.texte("hud_abri")),
    };
    (c.glyphe(), texte)
}

/// L'en-tête de la page Corps : le chiffre (en gras) et l'état (en normal), dans la langue.
pub fn entete_corps(e: &EtatJoueur, r: &Reglages, l: &Langue) -> (String, String) {
    (degres_dans(l, e.t_corps, 1), l.texte(langue::cle_corps(e.etat_corps(r))))
}

/// Ce que fait l'état du corps, en une phrase ; rien au calme.
fn effet_du_corps(etat: EtatCorps, l: &Langue) -> Option<String> {
    let faim = pourcent_de(corps::FAIM_AU_FROID - 1.0);
    let soif = pourcent_de(hydratation::SOIF_CORPS_CHAUD - 1.0);
    Some(match etat {
        EtatCorps::Normal => return None,
        EtatCorps::Frissons => l.remplir("corps_effet_frissons", &[&faim]),
        EtatCorps::Hypothermie => l.remplir("corps_effet_hypothermie", &[&faim]),
        EtatCorps::HypothermieSevere | EtatCorps::MortFroid => l.texte("corps_effet_vie"),
        EtatCorps::Chaud => l.remplir("corps_effet_chaud", &[&soif]),
        EtatCorps::Hyperthermie => l.texte("corps_effet_hyperthermie"),
        EtatCorps::CoupDeChaleur | EtatCorps::MortChaud => l.texte("corps_effet_vie"),
    })
}

pub fn page_corps(e: &EtatJoueur, r: &Reglages, l: &Langue) -> Page {
    let etat = e.etat_corps(r);
    let mut blocs = Vec::new();
    // La fièvre sur une ligne à part : l'en-tête ne garde que le chiffre et l'état.
    if r.modules.hydratation
        && let Some(f) = langue::cle_fievre(e.t_corps, e.maladie.symptomes(0).fievre)
    {
        blocs.push(Bloc::Texte(majuscule(&l.texte(f))));
    }
    if let Some(effet) = effet_du_corps(etat, l) {
        blocs.push(Bloc::Texte(effet));
    }
    let causes: Vec<_> = places::causes(e).into_iter().map(|c| glyphe_cause(c, e, l)).collect();
    if !causes.is_empty() {
        blocs.push(Bloc::Glyphes(causes));
    }
    let ressenti = if e.abri { "page_ressenti_dehors" } else { "page_ressenti" };
    blocs.push(Bloc::Texte(l.remplir(ressenti, &[&degres_dans(l, e.t_res, 0), &degres_dans(l, e.t_amb, 0)])));
    let faim = pourcent_de(corps::FAIM_AU_FROID - 1.0);
    let frissons = corps::seuil_frissons(r, e.graisses_basses(r));
    let regle = |cle: &str, t: f32| Bloc::Texte(l.remplir(cle, &[&seuil(l, t)]));
    let regles = vec![
        Bloc::Texte(l.remplir("regle_frissons", &[&seuil(l, frissons), &faim])),
        regle("regle_hypothermie", r.seuil_hypothermie),
        regle("regle_hypothermie_severe", r.seuil_hypothermie_severe),
        regle("regle_chaud", r.seuil_chaud),
        regle("regle_hyperthermie", r.seuil_hyperthermie),
        regle("regle_coup_de_chaleur", r.seuil_coup_de_chaleur),
    ];
    // La page montre déjà l'état et son effet : l'action est le remède.
    let actions = serveur::conseil_corps(e, etat, r).map(|a| a.remede(l)).into_iter().collect();
    Page { blocs, regles, actions }
}

/// « Un point toutes les 3 min » d'après les réglages et la difficulté.
fn minutes_par_point(r: &Reglages, l: &Langue) -> String {
    let s = hydratation::secondes_par_point_au_repos(r.secondes_par_point_soif, r.difficulte.facteur());
    sans_zero(l, s / 60.0, 1)
}

pub fn page_eau(e: &EtatJoueur, r: &Reglages, l: &Langue) -> Page {
    let mut blocs = Vec::new();
    let stade = e.maladie.stade();
    if places::stade_germe(stade).is_some() {
        blocs.push(Bloc::Glyphes(vec![(glyphes::GERME, majuscule(&l.texte(langue::cle_stade(stade))))]));
    }
    let regles = vec![
        Bloc::Texte(l.remplir("regle_eau_manque", &[&l.nombre(SEUIL_MANQUE, 0)])),
        Bloc::Texte(l.remplir("regle_eau_lenteur", &[&l.nombre(hydratation::SEUIL_LENTEUR, 0)])),
        Bloc::Texte(l.texte("regle_eau_zero")),
        Bloc::Texte(l.remplir("regle_eau_rythme", &[&minutes_par_point(r, l)])),
    ];
    let actions = serveur::conseil_eau(e, r).map(|a| a.remede(l)).or_else(|| conseil_du_stade(e, l)).into_iter().collect();
    Page { blocs, regles, actions }
}

/// Ce que fait le manque de chaque groupe qui a un effet.
fn effet_du_manque(groupe: usize, l: &Langue) -> String {
    match groupe {
        0 => l.texte("manque_glucides"),
        1 => l.texte("manque_proteines"),
        3 => l.texte("manque_graisses"),
        _ => String::new(),
    }
}

pub fn page_nutrition(e: &EtatJoueur, r: &Reglages, l: &Langue) -> Page {
    let effets = (0..GROUPES.len())
        .filter(|g| nutrition::EFFET_DU_MANQUE[*g])
        .map(|g| (glyphes::NUTRI[g], effet_du_manque(g, l)))
        .collect();
    let carence = l.nombre(nutrition::SEUIL_CARENCE, 0);
    let regles = vec![
        Bloc::Texte(l.remplir("regle_nutri_sous", &[&carence])),
        Bloc::Glyphes(effets),
        Bloc::Espace(1.0),
        Bloc::Texte(l.remplir("regle_nutri_alerte", &[&l.nombre(places::SEUIL_NUTRI, 0), &carence])),
        Bloc::Texte(l.remplir("regle_nutri_coeur", &[&l.nombre(nutrition::SEUIL_BIEN_NOURRI, 0)])),
        Bloc::Texte(l.remplir("regle_nutri_repetition", &[&pourcent_de(nutrition::PERTE_REPETITION)])),
    ];
    // Une action par groupe en manque ; les tiges et les règles disent lequel et ce qu'il fait.
    let actions = serveur::conseils_nutrition(e, r).into_iter().map(|a| a.remede(l)).collect();
    Page { blocs: Vec::new(), regles, actions }
}

/// `ciel` : `None` dans le Nether, l'End ou sous terre (ni ciel ni vent). Le ciel et le vent se
/// lisent comme sur la carte.
pub fn page_saison(e: &EtatJoueur, r: &Reglages, d: &Date, ciel: Option<CielVu>, l: &Langue) -> Page {
    let mut page = Page::default();
    if let Some(c) = ciel {
        let glyphe_vent = if super::places::vent_brule(e) {
            glyphes::VENT_BRULANT
        } else {
            glyphes::VENT
        };
        page.blocs.push(Bloc::Glyphes(vec![(c.glyphe(), ligne_ciel(l, c)), (glyphe_vent, vent(l, e))]));
    }
    if r.modules.cultures {
        let fois = ((1.0 / cultures::CHANCE_RECUL).round() as u32).to_string();
        let deg = |x: f32| l.nombre(x, 0);
        page.regles = vec![
            Bloc::Texte(l.remplir("regle_cultures_gel", &[&fois])),
            Bloc::Texte(l.remplir("regle_paillage", &[&deg(cultures::PROTECTION_PAILLAGE)])),
            Bloc::Texte(l.remplir(
                "regle_voile",
                &[&deg(cultures::PROTECTION_VOILE), &pourcent_de(cultures::PERTE_POUSSE_VOILE)],
            )),
            Bloc::Texte(l.remplir("regle_ombriere", &[&deg(cultures::PROTECTION_OMBRIERE)])),
            // Les quatre morts, et ce qu'il en reste (revue E1 du lot D).
            Bloc::Texte(l.texte("regle_cultures_mort")),
            Bloc::Texte(l.texte("regle_cultures_paille")),
            Bloc::Texte(l.texte("regle_cultures_etat")),
        ];
        page.actions.extend(conseil_cultures(e.t_amb, d.saison, l));
    }
    page
}

/// Le conseil des cultures d'après l'air que le joueur sent, jugé au seuil du blé (revue E7 du
/// lot D) ; en automne, « Récoltez avant les gelées ».
fn conseil_cultures(t: f32, saison: Saison, l: &Langue) -> Vec<String> {
    let mut v = Vec::new();
    let Some(ble) = cultures::plage("minecraft:wheat") else { return v };
    let deg = |x: f32| l.nombre(x, 0);
    if t < ble.gel + cultures::ALERTE_GEL {
        v.push(l.remplir("conseil_cultures_gel", &[&deg(t), &deg(ble.gel)]));
    } else if ble.chaleur.is_some_and(|c| t > c - cultures::ALERTE_GEL) {
        v.push(l.remplir("conseil_cultures_chaleur", &[&deg(t)]));
    } else if saison == Saison::Hiver {
        v.push(l.texte("conseil_cultures_hiver"));
    }
    if saison == Saison::Automne {
        v.push(l.texte("conseil_cultures_automne"));
    }
    v
}

/// L'en-tête de la page Saison : « Hiver, jour 12 » et « Encore 16 jours » (« Dernier jour »).
pub fn entete_saison(d: &Date, l: &Langue) -> (String, String) {
    let jour = (d.jour_saison + 1).to_string();
    (l.remplir("hud_saison_jour", &[&majuscule(&nom_saison(l, d.saison)), &jour]), encore(d, l))
}

/// Les clés de l'apport d'un aliment, dans l'ordre de `nutrition::GROUPES`.
const CLES_APPORT: [&str; 4] = ["apport_glucides", "apport_proteines", "apport_vegetaux", "apport_graisses"];

/// L'apport d'un aliment, pour son infobulle : « Glucides +25 % ». L'infobulle est un texte du jeu :
/// une clé, que le jeu du joueur traduit.
pub fn lignes_apport(apport: [f32; 4]) -> Vec<mod_api::Text> {
    CLES_APPORT
        .iter()
        .zip(apport)
        .filter(|(_, v)| *v > 0.0)
        .map(|(cle, v)| eau::message(cle, vec![format::nombre_texte(v, 0)]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::{hydratation, maladie::Maladie, nutrition, saisons};
    use crate::jeu::langue::essais::{anglais, francais};

    /// Les textes français des fichiers de langue mettent une espace insécable avant « : » et « % ».
    const NB: char = '\u{a0}';

    fn textes(blocs: &[Bloc]) -> Vec<String> {
        blocs
            .iter()
            .filter_map(|b| match b {
                Bloc::Texte(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn les_seuils_ecrits_suivent_le_code() {
        let r = Reglages::default();
        let fr = francais();
        // Page Eau : « À 6 ou moins », « À 3 ou moins : lenteur », « À 0 : dégâts ».
        let s = |n| hydratation::effets(&hydratation::Soif { niveau: n, reserve: 0.0 });
        assert!(s(6.0).sprint_interdit && s(6.0).regeneration_coupee && !s(6.5).sprint_interdit);
        assert!(s(3.0).lenteur && !s(3.5).lenteur);
        assert!(s(0.0).degats && !s(0.5).degats);
        let eau = textes(&page_eau(&EtatJoueur::default(), &r, &fr).regles);
        assert_eq!(eau[0], format!("À 6 ou moins{NB}: ni course, ni régénération."));
        assert_eq!(eau[1], format!("À 3 ou moins{NB}: lenteur."));
        // Page Nutrition : « Sous 20 % », « au-dessus de 60 % », « 20 % de moins ».
        assert_eq!((nutrition::malus(19.9), nutrition::malus(20.0)), (1, 0));
        let n = nutrition::Nutrition { jauges: [60.5; 4], derniers: vec![] };
        assert!(nutrition::bien_nourri(&n));
        let mut repete = nutrition::Nutrition { jauges: [0.0; 4], derniers: vec![] };
        nutrition::manger(&mut repete, "minecraft:bread");
        assert_eq!(nutrition::apport_effectif(&repete, "minecraft:bread").unwrap()[0], 25.0 * 0.8);
        let nu = textes(&page_nutrition(&EtatJoueur::default(), &r, &fr).regles);
        assert_eq!(nu[0], format!("Sous 20{NB}%{NB}:"));
        assert_eq!(nu[1], format!("! dès 30{NB}%{NB}: mangez avant 20{NB}%."));
        assert_eq!(nu[2], format!("Les quatre au-dessus de 60{NB}%{NB}: cœur doré au réveil."));
        assert_eq!(nu[3], format!("Un même plat répété rapporte 20{NB}% de moins."));
        // Page Saison : paillage +3 °C, voile +4 °C, une fois sur quatre.
        use crate::domaine::cultures::{Situation, Verdict, plage, verdict};
        let ble = plage("minecraft:wheat").unwrap();
        let froid = ble.gel - 0.5;
        assert_eq!(verdict(&ble, froid - 3.0, &Situation { paillage: true, ..Situation::default() }, 0.1), Verdict::Recule);
        assert_eq!(verdict(&ble, froid - 2.0, &Situation { paillage: true, ..Situation::default() }, 0.1), Verdict::Pousse);
        assert_eq!(verdict(&ble, froid - 3.0, &Situation { voile: true, ..Situation::default() }, 0.1), Verdict::Pousse);
        assert_eq!(verdict(&ble, froid, &Situation::default(), 0.24), Verdict::Recule);
        assert_eq!(verdict(&ble, froid, &Situation::default(), 0.26), Verdict::Arret);
        let d = saisons::date(28 * 3 + 2, 0.5, 28);
        let sa = textes(&page_saison(&EtatJoueur::default(), &r, &d, None, &fr).regles);
        assert_eq!(sa[0], format!("Cultures{NB}: hors de leur plage (gel, chaleur), elles perdent un stade une fois sur 4."));
        assert_eq!(sa[1], format!("Paillage{NB}: +3{NB}°C"));
        assert_eq!(sa[2], format!("Voile d'hivernage{NB}: +4{NB}°C, pousse -20{NB}%"));
        // conseils calculés : le froid d'après le seuil du blé, l'automne, la chaleur
        let ble = plage("minecraft:wheat").unwrap();
        let gel = conseil_cultures(ble.gel, Saison::Printemps, &fr);
        assert!(gel[0].contains("Paillez ou voilez"), "{gel:?}");
        assert_eq!(conseil_cultures(15.0, Saison::Automne, &fr), vec!["Récoltez avant les gelées.".to_string()]);
        assert!(conseil_cultures(15.0, Saison::Ete, &fr).is_empty());
        assert!(conseil_cultures(ble.chaleur.unwrap(), Saison::Ete, &fr)[0].contains("ombrière"));
        // Page Corps : seuils des réglages, la faim 30 % plus vite au froid.
        let corps = textes(&page_corps(&EtatJoueur::default(), &r, &fr).regles);
        assert_eq!(corps[0], format!("Sous 36,5 °C{NB}: frissons, la faim vient 30{NB}% plus vite."));
        assert_eq!(corps[1], format!("Sous 35 °C{NB}: hypothermie, lenteur, minage ralenti."));
        assert_eq!(corps[3], format!("Au-dessus de 37,5 °C{NB}: chaud, vous avez soif plus vite."));
        assert_eq!(crate::domaine::corps::FAIM_AU_FROID, 1.3);
        // L'état chaud fait bien boire plus (`hydratation::multiplicateur`).
        let b = |c| hydratation::Besoins { t_res: 20.0, corps: c, sprint: false, minage: false, maladie: 1.0 };
        assert!(hydratation::multiplicateur(&b(EtatCorps::Chaud)) > hydratation::multiplicateur(&b(EtatCorps::Normal)));
    }

    #[test]
    fn la_page_corps_dit_l_effet_des_frissons_et_les_causes() {
        let r = Reglages::default();
        let e = EtatJoueur { t_corps: 35.2, t_amb: 2.0, vent: 42.0, mouillure: 0.4, ..EtatJoueur::default() };
        let fr = francais();
        let p = page_corps(&e, &r, &fr);
        assert_eq!(p.blocs[0], Bloc::Texte(format!("Effet{NB}: vous brûlez plus, la faim vient 30{NB}% plus vite.")));
        let Bloc::Glyphes(g) = &p.blocs[1] else { panic!("{p:?}") };
        assert_eq!(g[0].1, "Vent 42\u{a0}km/h");
        assert_eq!(g[1].1, format!("Mouillé à 40{NB}%"));
        assert_eq!(p.actions, vec![serveur::Avertissement::Frissons.remede(&fr)]);
    }

    #[test]
    fn la_page_corps_n_est_pas_vide_au_calme() {
        let r = Reglages::default();
        let e = EtatJoueur { t_res: 18.0, t_amb: 14.0, ..EtatJoueur::default() };
        let fr = francais();
        let p = page_corps(&e, &r, &fr);
        assert_eq!(p.blocs, vec![Bloc::Texte("Ressenti 18 °C · air 14 °C".into())]);
        assert_eq!(p.regles.len(), 6);
        assert!(p.actions.is_empty());
        // Graisses basses : la zone des frissons remonte, la page le dit.
        let mut maigre = e.clone();
        maigre.nutrition.jauges[3] = 10.0;
        let t = textes(&page_corps(&maigre, &r, &fr).regles);
        assert_eq!(t[0], format!("Sous 36,8 °C{NB}: frissons, la faim vient 30{NB}% plus vite."));
    }

    #[test]
    fn chaque_page_garde_son_action_quand_un_autre_domaine_est_plus_grave() {
        // Frissons, soif 5, protéines 10 % : la barre d'action dit la soif, chaque page la sienne.
        let r = Reglages::default();
        let mut e = EtatJoueur { t_corps: 36.0, ..EtatJoueur::default() };
        e.soif.niveau = 5.0;
        e.nutrition.jauges = [70.0, 10.0, 70.0, 70.0];
        let fr = francais();
        assert_eq!(page_corps(&e, &r, &fr).actions, vec!["Abritez-vous, séchez-vous ou approchez d'un feu.".to_string()]);
        assert_eq!(page_eau(&e, &r, &fr).actions, vec!["Buvez.".to_string()]);
        assert_eq!(page_nutrition(&e, &r, &fr).actions, vec!["Mangez viande ou poisson.".to_string()]);
        // La carte dit le texte entier, comme la barre d'action.
        assert_eq!(
            carte_soif(&e, &r, &fr).lignes.last().unwrap(),
            &(format!("Vous avez soif{NB}: vous ne pouvez plus courir. Buvez."), Ton::Carence)
        );
        assert_eq!(
            serveur::Avertissement::Glucides.texte(&fr),
            format!("Manque de glucides{NB}: vous minez plus lentement. Mangez du pain ou des pommes de terre.")
        );
        assert_eq!(carte_soif(&e, &r, &anglais()).lignes.last().unwrap().0, "You are thirsty: you can no longer sprint. Drink.");
        // Deux groupes en manque : deux actions.
        e.nutrition.jauges[0] = 5.0;
        assert_eq!(page_nutrition(&e, &r, &fr).actions.len(), 2);
    }

    #[test]
    fn la_page_eau_suit_les_reglages_la_difficulte_et_la_maladie() {
        use crate::domaine::reglages::Difficulte;
        let r = Reglages { secondes_par_point_soif: 240.0, ..Reglages::default() };
        let e = EtatJoueur::default();
        let fr = francais();
        let p = page_eau(&e, &r, &fr);
        assert_eq!(
            p.regles[3],
            Bloc::Texte("Un point toutes les 4\u{a0}min au repos, plus vite à l'effort, au chaud ou malade.".into())
        );
        assert!(p.actions.is_empty());
        // Difficulté exigeante : 180 s / 1,4.
        let ex = Reglages { difficulte: Difficulte::Exigeante, ..Reglages::default() };
        assert!(matches!(&page_eau(&e, &ex, &fr).regles[3], Bloc::Texte(t) if t.starts_with("Un point toutes les 2,1\u{a0}min")));
        assert!(matches!(&page_eau(&e, &ex, &anglais()).regles[3], Bloc::Texte(t) if t.starts_with("One point every 2.1\u{a0}min")));
        let malade = EtatJoueur { maladie: Maladie { gravite: 40.0, ..Maladie::default() }, ..e };
        let p = page_eau(&malade, &r, &fr);
        assert!(p.blocs.iter().any(|b| matches!(b, Bloc::Glyphes(g) if g[0].0 == glyphes::GERME)));
        assert_eq!(p.actions.len(), 1);
        // Le conseil du stade, dans la langue du joueur.
        let stade = malade.maladie.stade();
        let cle = crate::jeu::langue::cle_message_stade(stade).unwrap();
        assert_eq!(p.actions[0], fr.texte(cle));
        let en = page_eau(&malade, &r, &anglais());
        assert_eq!(en.actions[0], anglais().texte(cle));
        assert!(en.actions[0].is_ascii(), "{:?}", en.actions);
    }

    #[test]
    fn la_carte_nutrition_previent_avant_le_manque() {
        let mut e = EtatJoueur::default();
        e.nutrition.jauges = [55.0, 26.0, 26.0, 12.0];
        let c = carte_nutrition(&e, &francais());
        assert_eq!(c.titre, "Nutrition");
        assert_eq!(c.lignes[0], (format!("Glucides 55{NB}%"), Ton::Normal));
        assert_eq!(c.lignes[1], (format!("! Protéines 26{NB}%{NB}: bientôt en manque"), Ton::Carence));
        assert_eq!(c.lignes[2], (format!("Végétaux 26{NB}%{NB}: pas de cœur doré"), Ton::Normal));
        assert_eq!(c.lignes[3], (format!("! Graisses 12{NB}%{NB}: en manque"), Ton::Carence));
        let en = carte_nutrition(&e, &anglais());
        // En anglais, pas d'espace avant « % ».
        assert_eq!(en.lignes[0], ("Carbohydrates 55%".into(), Ton::Normal));
        assert_eq!(en.lignes[1], ("! Proteins 26%: running low".into(), Ton::Carence));
        assert_eq!(en.lignes[2], ("Vegetables 26%: no golden heart".into(), Ton::Normal));
        assert_eq!(en.lignes[3], ("! Fats 12%: lacking".into(), Ton::Carence));
    }

    #[test]
    fn la_saison_compte_les_jours_restants() {
        let d = saisons::date(28 * 3 + 11, 0.5, 28);
        assert_eq!(d.saison, Saison::Hiver);
        let (fr, en) = (francais(), anglais());
        assert_eq!(entete_saison(&d, &fr), ("Hiver, jour 12".into(), "Encore 16 jours".into()));
        let e = EtatJoueur::default();
        let ciel = Some(CielVu::Beau);
        assert_eq!(carte_saison(&e, &d, ciel, &fr).titre, "Hiver, jour 12 sur 28");
        assert_eq!(lignes_medaillon(&e, &d, true, &fr)[0].0, "Hiver · jour 12");
        let p = saisons::date(19, 0.5, 28);
        assert_eq!(carte_saison(&e, &p, ciel, &fr).lignes.last().unwrap().0, "Encore 8 jours de printemps");
        let ete = saisons::date(28 + 26, 0.5, 28);
        assert_eq!(carte_saison(&e, &ete, ciel, &fr).lignes.last().unwrap().0, "Encore 1 jour d'été");
        let dernier = saisons::date(28 * 4 - 1, 0.5, 28);
        assert_eq!(entete_saison(&dernier, &fr).1, "Dernier jour");
        assert_eq!(carte_saison(&e, &dernier, ciel, &fr).lignes.last().unwrap().0, "Dernier jour de l'hiver");
        // En anglais.
        assert_eq!(entete_saison(&d, &en), ("Winter, day 12".into(), "16 more days".into()));
        assert_eq!(carte_saison(&e, &d, ciel, &en).titre, "Winter, day 12 of 28");
        assert_eq!(lignes_medaillon(&e, &d, true, &en)[0].0, "Winter · day 12");
        assert_eq!(carte_saison(&e, &p, ciel, &en).lignes.last().unwrap().0, "8 more days of spring");
        assert_eq!(carte_saison(&e, &ete, ciel, &en).lignes.last().unwrap().0, "1 more day of summer");
        assert_eq!(carte_saison(&e, &dernier, ciel, &en).lignes.last().unwrap().0, "Last day of winter");
        assert_eq!(carte_saison(&e, &d, ciel, &en).lignes[0].0, "Sky: fair weather");
    }

    #[test]
    fn sans_ciel_ni_ciel_ni_vent() {
        let d = saisons::date(3, 0.5, 28);
        let e = EtatJoueur { t_amb: 5.0, vent: 42.0, ..EtatJoueur::default() };
        let fr = francais();
        let c = carte_saison(&e, &d, None, &fr);
        assert!(c.lignes.iter().all(|(l, _)| !l.starts_with("Ciel") && !l.starts_with("Vent")));
        assert_eq!(lignes_medaillon(&e, &d, false, &fr).len(), 1);
        assert_eq!(lignes_medaillon(&e, &d, true, &fr)[1].0, "Vent 42\u{a0}km/h");
        assert!(page_saison(&e, &Reglages::default(), &d, None, &fr).blocs.is_empty());
        let nuit = carte_saison(&e, &d, Some(CielVu::NuitClaire), &fr);
        assert_eq!(nuit.lignes[0].0, format!("Ciel{NB}: nuit claire"));
        assert_eq!(nuit.lignes[1].0, "Vent 42\u{a0}km/h");
        let en = carte_saison(&e, &d, Some(CielVu::NuitClaire), &anglais());
        assert_eq!((en.lignes[0].0.as_str(), en.lignes[1].0.as_str()), ("Sky: clear night", "Wind 42\u{a0}km/h"));
    }

    #[test]
    fn l_apport_s_ecrit_par_groupe() {
        use crate::jeu::langue::essais::{rendre, table};
        let pain = lignes_apport(nutrition::apport("minecraft:bread").unwrap());
        assert_eq!(pain.len(), 1);
        assert_eq!(rendre(&pain[0], &table("fr_fr")), format!("Glucides +25{NB}%"));
        assert_eq!(rendre(&pain[0], &table("en_us")), "Carbohydrates +25%");
        // Une clé par groupe, dans l'ordre de `GROUPES`, avec son texte dans les deux langues.
        assert_eq!(CLES_APPORT.len(), GROUPES.len());
        for langue in ["fr_fr", "en_us"] {
            let t = table(langue);
            for c in CLES_APPORT {
                assert!(t.contains_key(&format!("{}{c}", crate::jeu::langue::PREFIXE)), "{langue} : {c}");
            }
        }
    }

    #[test]
    fn une_page_du_carnet_se_lit_en_anglais() {
        let r = Reglages::default();
        let en = anglais();
        // Frissons, mouillé, au vent, soif, protéines en manque.
        let mut e = EtatJoueur { t_corps: 35.2, t_res: 1.0, t_amb: 2.0, vent: 42.0, mouillure: 0.4, ..EtatJoueur::default() };
        e.soif.niveau = 5.0;
        e.nutrition.jauges = [70.0, 10.0, 70.0, 70.0];
        let corps = page_corps(&e, &r, &en);
        assert_eq!(corps.blocs[0], Bloc::Texte("Effect: you burn more, hunger comes 30% faster.".into()));
        let Bloc::Glyphes(g) = &corps.blocs[1] else { panic!("{corps:?}") };
        assert_eq!(g[1].1, "Wet 40%");
        assert_eq!(textes(&corps.regles)[0], "Below 36.5 °C: shivering, hunger comes 30% faster.");
        assert_eq!(corps.actions, vec!["Take shelter, dry off or get close to a fire.".to_string()]);
        let eau = page_eau(&e, &r, &en);
        assert_eq!(textes(&eau.regles)[0], "At 6 or less: no sprinting, no regeneration.");
        assert_eq!(eau.actions, vec!["Drink.".to_string()]);
        let nutri = page_nutrition(&e, &r, &en);
        assert_eq!(textes(&nutri.regles)[0], "Below 20%:");
        assert_eq!(nutri.actions, vec!["Eat meat or fish.".to_string()]);
        let d = saisons::date(28 * 2 + 3, 0.5, 28);
        let saison = page_saison(&e, &r, &d, None, &en);
        assert_eq!(textes(&saison.regles)[1], format!("Mulch: +3{NB}°C"));
        assert!(saison.actions.iter().any(|a| a == "Harvest before the frosts."), "{:?}", saison.actions);
        // Rien de français dans les pages anglaises : aucune lettre accentuée.
        for p in [&corps, &eau, &nutri, &saison] {
            for b in p.tous() {
                let t = match b {
                    Bloc::Texte(t) | Bloc::Action(t) => t,
                    Bloc::Glyphes(g) => g.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" "),
                    Bloc::Espace(_) => continue,
                };
                assert!(!t.chars().any(|c| "éèêàâçôûù".contains(c)), "{t}");
            }
        }
        // Les titres des onglets.
        assert_eq!(Onglet::Eau.titre(&en), "Water and sickness");
        assert_eq!(Onglet::Saison.titre(&francais()), "Saison et météo");
    }

    #[test]
    fn la_carte_temperature_dit_le_lieu_et_l_etat() {
        let r = Reglages::default();
        let e = EtatJoueur { t_corps: 37.4, t_res: 24.0, t_amb: 14.0, ..EtatJoueur::default() };
        let (fr, en) = (francais(), anglais());
        let c = carte_temperature(&e, &r, None, Some(Tendance::Hausse), &fr);
        assert_eq!(c.titre, "Température");
        assert_eq!(c.lignes[0].0, "Corps 37,4 °C, en hausse");
        assert_eq!(c.lignes[1].0, "Ressenti 24 °C (air 14 °C)");
        assert_eq!(c.lignes[2].0, "Pas d'abri · sec");
        let froid = EtatJoueur { t_corps: 34.8, ..e.clone() };
        let c = carte_temperature(&froid, &r, Some(Danger::Froid), Some(Tendance::Baisse), &fr);
        assert_eq!(c.lignes[0], ("Corps 34,8 °C · hypothermie, en baisse".into(), Ton::Froid));
        // En anglais : les mots, et le point décimal.
        let c = carte_temperature(&e, &r, None, Some(Tendance::Hausse), &en);
        assert_eq!(c.titre, "Temperature");
        assert_eq!(c.lignes[0].0, "Body 37.4 °C, rising");
        assert_eq!(c.lignes[1].0, "Feels like 24 °C (air 14 °C)");
        assert_eq!(c.lignes[2].0, "No shelter · dry");
        let c = carte_temperature(&froid, &r, Some(Danger::Froid), Some(Tendance::Baisse), &en);
        assert_eq!(c.lignes[0].0, "Body 34.8 °C · hypothermia, falling");
        let abri = EtatJoueur { abri: true, t_interieur: 18.0, mouillure: 0.4, ..e };
        let c = carte_temperature(&abri, &r, None, None, &en);
        assert_eq!(c.lignes[2].0, "Sheltered, 18 °C · wet 40%");
        let dehors = EtatJoueur { vent: 42.0, ..EtatJoueur::default() };
        if places::vent_compte(&dehors) {
            let c = carte_temperature(&dehors, &r, None, None, &en);
            assert_eq!(c.lignes.last().unwrap().0, "No shelter · wind 42\u{a0}km/h · dry");
        }
        // La tempête se dit tempête (quatrième passe), comme cause du froid ou de la chaleur.
        let tempete = EtatJoueur { vent: 182.0, t_amb: -10.0, ..EtatJoueur::default() };
        assert!(places::vent_compte(&tempete));
        let c = carte_temperature(&tempete, &r, None, None, &fr);
        assert_eq!(c.lignes.last().unwrap().0, "Pas d'abri · tempête 182\u{a0}km/h, dangereuse · sec");
        assert_eq!(vent(&fr, &tempete), "Tempête 182\u{a0}km/h, dangereuse");
        assert_eq!(vent(&fr, &EtatJoueur { vent: 120.0, ..tempete.clone() }), "Tempête 120\u{a0}km/h");
        assert_eq!(vent(&en, &EtatJoueur { vent: 89.0, ..tempete.clone() }), "Wind 89\u{a0}km/h");
        let brulante = EtatJoueur { vent: 182.0, t_amb: 45.0, ..EtatJoueur::default() };
        assert!(places::vent_compte(&brulante));
        let c = carte_temperature(&brulante, &r, None, None, &fr);
        assert_eq!(c.lignes.last().unwrap().0, "Pas d'abri · tempête 182\u{a0}km/h, dangereuse · sec");
        // Le vent du jour plafonne à 90 en altitude : ce n'est pas une tempête (revue E1).
        assert_eq!(vent(&fr, &EtatJoueur { vent: 90.0, ..tempete }), "Vent 90\u{a0}km/h");
    }

    #[test]
    fn la_fievre_se_lit_dans_la_langue() {
        let r = Reglages::default();
        let e = EtatJoueur { t_corps: 38.6, maladie: Maladie { gravite: 60.0, ..Maladie::default() }, ..EtatJoueur::default() };
        let fievre_fr = fievre(&e, &r);
        let c = carte_temperature(&e, &r, None, None, &anglais());
        let ligne = c.lignes.iter().find(|(_, ton)| *ton == Ton::Chaud).map(|(t, _)| t.as_str());
        // Le domaine dit la fièvre (ou ses frissons) ; la carte la dit en anglais.
        match fievre_fr {
            Some("fièvre") => assert_eq!(ligne, Some("Fever")),
            Some(_) => assert_eq!(ligne, Some("Fever chills")),
            None => assert_eq!(ligne, None),
        }
        let c = carte_temperature(&e, &r, None, None, &francais());
        let ligne = c.lignes.iter().find(|(_, ton)| *ton == Ton::Chaud).map(|(t, _)| t.clone());
        assert_eq!(ligne, fievre_fr.map(majuscule));
    }

    #[test]
    fn sans_fichier_de_langue_les_cartes_restent_lisibles() {
        // Clés absentes (fichiers de langue pas régénérés) : des mots et les chiffres, jamais la clé
        // brute du jeu ; la virgule du mod.
        let vide = crate::jeu::langue::Langue::default();
        let e = EtatJoueur { t_corps: 37.4, t_res: 24.0, t_amb: 14.0, ..EtatJoueur::default() };
        let c = carte_temperature(&e, &Reglages::default(), None, None, &vide);
        assert_eq!(c.titre, "temperature");
        assert_eq!(c.lignes[0].0, "corps 37,4 °C");
        for carte in [c, carte_soif(&e, &Reglages::default(), &vide), carte_nutrition(&e, &vide)] {
            for (l, _) in carte.lignes.iter().chain([(carte.titre.clone(), Ton::Normal)].iter()) {
                assert!(!l.contains("realistic_survival") && !l.contains("%s") && !l.contains("hud_"), "{l}");
            }
        }
    }

    #[test]
    fn l_eau_s_ecrit_sur_20_partout() {
        let mut e = EtatJoueur::default();
        e.soif.niveau = 8.2;
        assert_eq!(eau_sur_20(&e, &francais()), "9 sur 20");
        assert_eq!(carte_soif(&e, &Reglages::default(), &francais()).lignes[0].0, format!("Eau{NB}: 9 sur 20"));
        assert_eq!(carte_soif(&e, &Reglages::default(), &anglais()).titre, "Thirst");
        assert_eq!(carte_soif(&e, &Reglages::default(), &anglais()).lignes[0].0, "Water: 9 out of 20");
        // La maladie : le stade traduit, et sa cause quand elle vient d'un aliment avarié.
        e.maladie = Maladie { gravite: 40.0, avarie: true, ..Maladie::default() };
        let stade = e.maladie.stade();
        let c = carte_soif(&e, &Reglages::default(), &anglais());
        let nom = anglais().texte(crate::jeu::langue::cle_stade(stade));
        assert_eq!(c.lignes[1].0, format!("Sick: {nom} (spoiled food)"));
        let c = carte_soif(&e, &Reglages::default(), &francais());
        assert_eq!(c.lignes[1].0, format!("Malade{NB}: {} (aliment avarié)", stade.nom()));
    }

    #[test]
    fn les_onglets_suivent_les_modules() {
        let mut r = Reglages::default();
        assert_eq!(Onglet::actifs(&r).len(), 4);
        r.modules.hydratation = false;
        r.modules.saisons = false;
        assert_eq!(Onglet::actifs(&r), vec![Onglet::Corps, Onglet::Nutrition, Onglet::Saison]);
        r.modules.meteo = false;
        r.modules.temperature = false;
        r.modules.nutrition = false;
        assert!(Onglet::actifs(&r).is_empty());
    }
}
