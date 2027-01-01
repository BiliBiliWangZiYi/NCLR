//! Garder l'eau, la rendre pure et en tirer du sel (§9.2, §9.3, §10 C et §11 de la conception,
//! lot B du 15/12/2026) : gourdes, filtre à charbon, bouilloire, chaudron sur le feu, boissons qui
//! refroidissent.
//!
//! Les règles de la soif (ce que donne une boisson) sont dans `hydratation` ; la provenance d'une
//! eau et son risque sont dans `maladie`. Ce module dit seulement ce que devient l'eau.
//!
//! Les refus et descriptions rendus ici sont des **clés de message** (`message.realistic_survival.<clé>`
//! dans les fichiers de langue) : le texte, en français et en anglais, est écrit par
//! `outils/contenu.py`.

use super::maladie::Provenance;

// ---------------------------------------------------------------- mélanges

/// Rang d'une eau, de la plus saine à la plus mauvaise. L'eau de mer gâte tout : elle est salée.
fn rang(p: Provenance) -> u8 {
    match p {
        Provenance::Pure => 0,
        Provenance::Souterraine => 1,
        Provenance::Riviere => 2,
        Provenance::Lac | Provenance::Inconnue => 3,
        Provenance::Marais => 4,
        Provenance::Mer => 5,
    }
}

/// Ce que devient une eau `contenu` quand on lui ajoute de l'eau `ajout` : la pire des deux, à
/// rang égal l'eau ajoutée. Une seule règle pour la gourde, la bouilloire et le chaudron.
///
/// Écart au cahier (§9.3, « Mélange ») : le cahier donne au mélange d'une eau brute dans une eau
/// pure **la provenance de l'eau ajoutée** ; il ne dit rien du mélange de deux eaux brutes. Garder
/// la pire des deux couvre les deux cas et ne rend jamais une eau plus saine qu'elle n'était
/// (choix de Claude, à valider par Kolann, noté dans `vault/13`).
pub fn melanger(contenu: Provenance, ajout: Provenance) -> Provenance {
    if rang(contenu) > rang(ajout) { contenu } else { ajout }
}

// ---------------------------------------------------------------- gourdes

/// Les deux gourdes du mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modele {
    /// Gourde en cuir : 3 gorgées d'eau (cahier §11.1).
    Cuir,
    /// Gourde isotherme : 5 gorgées ; elle garde aussi une tisane ou une boisson fraîche.
    Isotherme,
}

impl Modele {
    pub const fn capacite(self) -> u8 {
        match self {
            Modele::Cuir => 3,
            Modele::Isotherme => 5,
        }
    }

    /// Garde-t-elle l'effet d'une tisane ou d'une boisson fraîche ?
    pub const fn isotherme(self) -> bool {
        matches!(self, Modele::Isotherme)
    }
}

/// Ce que contient une gourde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contenu {
    Eau(Provenance),
    /// Tisane chaude (gourde isotherme seulement).
    Tisane,
    /// Boisson fraîche (gourde isotherme seulement).
    Fraiche,
}

impl Contenu {
    /// Code gardé dans les données de la gourde : celui de la provenance pour l'eau.
    pub fn code(self) -> &'static str {
        match self {
            Contenu::Eau(p) => p.code(),
            Contenu::Tisane => "tisane",
            Contenu::Fraiche => "fraiche",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Contenu> {
        match code {
            "tisane" => Some(Contenu::Tisane),
            "fraiche" => Some(Contenu::Fraiche),
            c => Provenance::depuis_code(c).map(Contenu::Eau),
        }
    }

    /// Une boisson qui réchauffe ou rafraîchit, et refroidit ou tiédit avec le temps.
    pub fn a_un_effet(self) -> bool {
        !matches!(self, Contenu::Eau(_))
    }
}

/// Une gourde : son modèle, son contenu et ses gorgées. Vide, elle n'a pas de contenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gourde {
    pub modele: Modele,
    pub contenu: Option<Contenu>,
    pub gorgees: u8,
}

impl Gourde {
    pub const fn vide(modele: Modele) -> Gourde {
        Gourde { modele, contenu: None, gorgees: 0 }
    }

    pub const fn capacite(&self) -> u8 {
        self.modele.capacite()
    }

    /// Une gourde lue sur un objet : des gorgées hors bornes ou un contenu sans gorgée donnent une
    /// gourde vide ou pleine, jamais une gourde impossible ; une tisane dans une gourde en cuir
    /// (objet fabriqué à la main) la vide.
    pub fn lue(modele: Modele, contenu: Option<Contenu>, gorgees: i64) -> Gourde {
        let gorgees = gorgees.clamp(0, modele.capacite() as i64) as u8;
        match contenu {
            Some(c) if gorgees > 0 && (!c.a_un_effet() || modele.isotherme()) => {
                Gourde { modele, contenu: Some(c), gorgees }
            }
            _ => Gourde::vide(modele),
        }
    }

    pub fn est_vide(&self) -> bool {
        self.contenu.is_none() || self.gorgees == 0
    }

    pub fn est_pleine(&self) -> bool {
        self.gorgees >= self.capacite()
    }

    /// L'eau qu'elle contient, s'il y en a.
    pub fn eau(&self) -> Option<Provenance> {
        match self.contenu {
            Some(Contenu::Eau(p)) if self.gorgees > 0 => Some(p),
            _ => None,
        }
    }

    /// Une gorgée bue (ou versée) : la gourde vidée n'a plus de contenu.
    pub fn moins(self, n: u8) -> Gourde {
        if self.gorgees <= n {
            Gourde::vide(self.modele)
        } else {
            Gourde { gorgees: self.gorgees - n, ..self }
        }
    }

    pub fn moins_une(self) -> Gourde {
        self.moins(1)
    }

    /// Ajoute `n` gorgées de `ajout` (au moins une, au plus jusqu'à la pleine). Une tisane ou une
    /// boisson fraîche ne va que dans une gourde isotherme vide ou qui en contient déjà ; l'eau se
    /// mélange (`melanger`).
    pub fn verser(self, ajout: Contenu, n: u8) -> Result<Gourde, &'static str> {
        if self.est_pleine() {
            return Err("gourde_pleine");
        }
        if ajout.a_un_effet() && !self.modele.isotherme() {
            return Err("isotherme_seule");
        }
        let contenu = match (self.contenu.filter(|_| self.gorgees > 0), ajout) {
            (None, a) => a,
            (Some(Contenu::Eau(c)), Contenu::Eau(a)) => Contenu::Eau(melanger(c, a)),
            (Some(c), a) if c == a => a,
            _ => return Err("gourde_autre_contenu"),
        };
        let gorgees = self.gorgees.saturating_add(n.max(1)).min(self.capacite());
        Ok(Gourde { contenu: Some(contenu), gorgees, ..self })
    }

    /// Le mélange a-t-il gâté l'eau ? Vrai quand la gourde contenait une eau plus saine que ce
    /// qu'elle contient après (le joueur en est prévenu).
    pub fn gatee_par(self, apres: Gourde) -> bool {
        matches!((self.eau(), apres.eau()), (Some(a), Some(b)) if a != b)
    }
}

/// Que fait un clic droit avec une gourde, vu d'ici ? Le serveur décide (`jeu::gourde`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geste {
    /// La gourde se remplit à la source visée.
    Remplir(Provenance),
    /// La bouteille de l'autre main se verse dedans.
    Transvaser,
    /// Une gorgée d'eau versée sur soi.
    Asperger,
    /// Une gourde vide ne se boit pas.
    Vide,
    /// Une pile de gourdes : une à la fois.
    Pile,
    /// On boit (le jeu s'en charge).
    Boire,
}

/// Ce que le joueur voit et tient quand il clique avec une gourde.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// Plus d'une gourde dans la pile tenue.
    pub pile: bool,
    pub accroupi: bool,
    /// Composante verticale du regard (1 : droit vers le haut).
    pub regard_y: f64,
    /// L'autre main tient une bouteille à verser (eau, tisane, boisson fraîche).
    pub bouteille_dans_l_autre_main: bool,
    /// L'eau de source visée, s'il y en a une à portée.
    pub source: Option<Provenance>,
}

/// Regard au-dessus duquel on se verse l'eau sur la tête : 45° vers le haut.
pub const REGARD_VERS_LE_HAUT: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// L'ordre des gestes (choix de Claude du 15/12/2026, à valider par Kolann) :
/// 1. accroupi, le regard à plus de 45° vers le haut, une gourde d'eau : s'en verser une gorgée
///    sur la tête ;
/// 2. accroupi, une bouteille dans l'autre main : la verser dans la gourde ;
/// 3. une source visée : remplir, seulement si la gourde est vide, ou si l'eau visée est celle
///    qu'elle contient déjà et qu'elle n'est pas pleine ;
/// 4. sinon boire, ou rien pour une gourde vide.
pub fn geste(g: Gourde, s: Situation) -> Geste {
    if s.pile {
        return Geste::Pile;
    }
    if s.accroupi && s.regard_y.is_finite() && s.regard_y > REGARD_VERS_LE_HAUT && g.eau().is_some() {
        return Geste::Asperger;
    }
    if s.accroupi && s.bouteille_dans_l_autre_main {
        return Geste::Transvaser;
    }
    if let Some(p) = s.source
        && (g.est_vide() || (g.eau() == Some(p) && !g.est_pleine()))
    {
        return Geste::Remplir(p);
    }
    if g.est_vide() { Geste::Vide } else { Geste::Boire }
}

/// Une gorgée d'eau versée sur soi : la mouillure monte de moitié (cahier §11.1).
pub const MOUILLURE_VERSEE: f32 = 0.5;
/// Et le corps perd un degré.
pub const FROID_VERSE: f32 = 1.0;
/// Le corps ne descend pas sous cette température par l'eau versée (le froid, lui, le peut).
pub const CORPS_PLANCHER_VERSE: f32 = 33.0;

/// Mouillure après une gorgée versée sur soi.
pub fn mouillure_versee(mouillure: f32) -> f32 {
    let m = if mouillure.is_finite() { mouillure } else { 0.0 };
    (m + MOUILLURE_VERSEE).clamp(0.0, 1.0)
}

/// Température du corps après une gorgée versée sur soi : -1 °C, sans descendre sous
/// `CORPS_PLANCHER_VERSE` (verser en boucle ne mène pas à l'hypothermie grave).
pub fn corps_apres_verse(t_corps: f32) -> f32 {
    if !t_corps.is_finite() {
        return t_corps;
    }
    if t_corps <= CORPS_PLANCHER_VERSE {
        return t_corps;
    }
    (t_corps - FROID_VERSE).max(CORPS_PLANCHER_VERSE)
}

// ---------------------------------------------------------------- boissons chaudes et fraîches

/// Une tisane reste chaude, une boisson fraîche reste fraîche, tant de tics dans sa bouteille
/// (deux minutes de jeu ; proposition du lot B, à valider en jeu).
pub const EFFET_EN_BOUTEILLE: i64 = 2_400;
/// Dans une gourde isotherme : dix minutes (cahier §11.1).
pub const EFFET_EN_ISOTHERME: i64 = 12_000;
/// Les dates d'effet s'arrondissent à la minute de jeu : deux tisanes faites dans la même minute
/// portent la même date et s'empilent.
pub const MINUTE: i64 = 1_200;

fn a_la_minute(t: i64) -> i64 {
    let r = t.rem_euclid(MINUTE);
    if r == 0 { t } else { t.saturating_add(MINUTE - r) }
}

/// La boisson a-t-elle encore son effet ? `jusqu_a` : le tic où il s'arrête, `None` pour une
/// boisson pas encore datée. Une date passée, nulle ou négative, ou plus lointaine que ce que
/// l'isotherme peut garder (objet fabriqué, autre monde dont l'horloge diffère) : refroidie.
pub fn encore_efficace(jusqu_a: Option<i64>, maintenant: i64) -> bool {
    match jusqu_a {
        None => true,
        Some(t) => {
            maintenant < t && t.saturating_sub(maintenant) <= a_la_minute(EFFET_EN_ISOTHERME) + MINUTE
        }
    }
}

/// La date d'une boisson qui sort de l'établi : chaude deux minutes, arrondie à la minute.
pub fn date_en_bouteille(maintenant: i64) -> i64 {
    a_la_minute(maintenant.saturating_add(EFFET_EN_BOUTEILLE))
}

/// La date d'une boisson versée dans une gourde. Dans l'isotherme, une boisson encore efficace le
/// reste dix minutes ; mêlée à une boisson déjà là, la date la plus proche compte. Une boisson
/// refroidie, ou versée hors de l'isotherme, est notée 0 : refroidie.
pub fn effet_verse(
    modele: Modele,
    boisson: Option<i64>,
    deja: Option<i64>,
    maintenant: i64,
) -> i64 {
    if !modele.isotherme() || !encore_efficace(boisson, maintenant) {
        return 0;
    }
    let versee = a_la_minute(maintenant.saturating_add(EFFET_EN_ISOTHERME));
    match deja {
        Some(d) if !encore_efficace(Some(d), maintenant) => 0,
        Some(d) => d.min(versee),
        None => versee,
    }
}

// ---------------------------------------------------------------- filtre à charbon

/// Eaux brutes qu'un filtre rend pures avant de s'user (cahier §11.1).
pub const USAGES_FILTRE: u32 = 8;

/// L'eau filtrée : pure, sauf l'eau de mer, dont le filtre n'ôte pas le sel.
pub fn filtrer(p: Provenance) -> Result<Provenance, &'static str> {
    match p {
        Provenance::Mer => Err("filtre_mer"),
        Provenance::Pure => Err("deja_potable"),
        _ => Ok(Provenance::Pure),
    }
}

// ---------------------------------------------------------------- chaleur sous l'eau

/// Les blocs qui, sous une bouilloire ou un chaudron, font bouillir l'eau (cahier §9.3) ; le feu
/// de camp seulement allumé. Le feu des âmes est froid dans tout le mod. Une seule liste : le mod
/// en tire aussi les blocs à surveiller (`jeu::bouilloire`).
pub const SOURCES_DE_CHALEUR: [&str; 4] =
    ["minecraft:campfire", "minecraft:fire", "minecraft:lava", "minecraft:magma_block"];

/// Ce bloc, sous une bouilloire ou un chaudron, fait-il bouillir l'eau ?
pub fn chauffe_l_eau(nom: &str, allume: bool) -> bool {
    let court = nom.rsplit(':').next().unwrap_or(nom);
    SOURCES_DE_CHALEUR
        .iter()
        .any(|s| s.rsplit(':').next() == Some(court))
        && (court != "campfire" || allume)
}

// ---------------------------------------------------------------- bouilloire

/// Eaux que tient une bouilloire (cahier §11.2).
pub const CAPACITE_BOUILLOIRE: u8 = 4;
/// Secondes sur le feu pour que l'eau douce boue, dès une eau (écart admis : le cahier parle de
/// 4 eaux en 30 s).
pub const EBULLITION_BOUILLOIRE: f32 = 30.0;
/// Secondes sur le feu pour que quatre eaux de mer laissent leur sel.
pub const SEL_BOUILLOIRE: f32 = 60.0;

/// Ce que contient une bouilloire : c'est l'état du bloc (`contenu` : la provenance de son eau,
/// `vide` ou `sel` ; `niveau` : ses eaux). La provenance est gardée, comme dans la gourde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bouilloire {
    Vide,
    /// De 1 à 4 eaux de cette provenance : pure, elle est bouillie.
    Eau(Provenance, u8),
    /// L'eau de mer est partie, il reste un sel à prendre.
    Sel,
}

impl Bouilloire {
    /// L'état lu sur le bloc ; un état inconnu donne une bouilloire vide.
    pub fn lue(contenu: &str, niveau: &str) -> Bouilloire {
        let n = niveau.parse::<u8>().unwrap_or(0).min(CAPACITE_BOUILLOIRE);
        match (contenu, Provenance::depuis_code(contenu), n) {
            ("sel", _, _) => Bouilloire::Sel,
            (_, Some(p), 1..) => Bouilloire::Eau(p, n),
            _ => Bouilloire::Vide,
        }
    }

    /// Les propriétés du bloc pour cet état.
    pub fn proprietes(self) -> (&'static str, u8) {
        match self {
            Bouilloire::Vide => ("vide", 0),
            Bouilloire::Eau(p, n) => (p.code(), n),
            Bouilloire::Sel => ("sel", 0),
        }
    }

    /// Les valeurs des propriétés `contenu` et `niveau` du bloc, dans l'ordre de ses états.
    pub fn valeurs_des_proprietes() -> (Vec<&'static str>, Vec<&'static str>) {
        let mut contenus = vec!["vide", "sel"];
        contenus.extend(Provenance::TOUTES.iter().map(|p| p.code()));
        (contenus, vec!["0", "1", "2", "3", "4"])
    }

    pub fn niveau(self) -> u8 {
        self.proprietes().1
    }

    /// On y verse `n` eaux de `p` (au plus jusqu'à la pleine) : elles se mélangent (`melanger`).
    /// Rend la bouilloire après et les eaux versées.
    pub fn verser(self, p: Provenance, n: u8) -> Result<(Bouilloire, u8), &'static str> {
        let place = CAPACITE_BOUILLOIRE.saturating_sub(self.niveau());
        let n = n.max(1).min(place);
        match self {
            Bouilloire::Sel => Err("bouilloire_sel"),
            _ if place == 0 => Err("bouilloire_pleine"),
            Bouilloire::Vide => Ok((Bouilloire::Eau(p, n), n)),
            Bouilloire::Eau(c, m) => Ok((Bouilloire::Eau(melanger(c, p), m + n), n)),
        }
    }

    /// On y puise `n` eaux au plus : leur provenance, combien, et la bouilloire après.
    pub fn puiser(self, n: u8) -> Option<(Provenance, u8, Bouilloire)> {
        let Bouilloire::Eau(p, m) = self else { return None };
        let pris = n.max(1).min(m);
        let apres = if pris >= m { Bouilloire::Vide } else { Bouilloire::Eau(p, m - pris) };
        Some((p, pris, apres))
    }

    /// Secondes de feu qu'il lui faut pour changer, ou `None` si le feu n'y fait rien : l'eau
    /// douce bout dès une eau ; l'eau de mer ne laisse son sel que pleine.
    pub fn a_chauffer(self) -> Option<f32> {
        match self {
            Bouilloire::Eau(Provenance::Mer, CAPACITE_BOUILLOIRE) => Some(SEL_BOUILLOIRE),
            Bouilloire::Eau(Provenance::Mer | Provenance::Pure, _) => None,
            Bouilloire::Eau(..) => Some(EBULLITION_BOUILLOIRE),
            _ => None,
        }
    }

    /// Ce qu'elle devient après `secondes` de feu, si c'est assez.
    pub fn apres_chauffe(self, secondes: f32) -> Option<Bouilloire> {
        let duree = self.a_chauffer()?;
        (secondes >= duree).then_some(match self {
            Bouilloire::Eau(Provenance::Mer, _) => Bouilloire::Sel,
            Bouilloire::Eau(_, n) => Bouilloire::Eau(Provenance::Pure, n),
            autre => autre,
        })
    }

    /// Ce que dit la bouilloire quand on la regarde de près (clic à main nue) : une clé de message
    /// et le nombre d'eaux.
    pub fn description(self) -> (&'static str, u8) {
        match self {
            Bouilloire::Vide => ("bouilloire_vide", 0),
            Bouilloire::Sel => ("bouilloire_sel_au_fond", 0),
            Bouilloire::Eau(Provenance::Pure, n) => (if n == 1 { "bouilloire_potable_1" } else { "bouilloire_potable" }, n),
            Bouilloire::Eau(Provenance::Mer, CAPACITE_BOUILLOIRE) => ("bouilloire_mer_pleine", CAPACITE_BOUILLOIRE),
            Bouilloire::Eau(Provenance::Mer, n) => (if n == 1 { "bouilloire_mer_1" } else { "bouilloire_mer" }, n),
            Bouilloire::Eau(_, n) => (if n == 1 { "bouilloire_a_bouillir_1" } else { "bouilloire_a_bouillir" }, n),
        }
    }
}

// ---------------------------------------------------------------- chaudron sur le feu

/// Secondes de feu pour que l'eau d'un chaudron boue, quel que soit son niveau (cahier §9.3,
/// proposition acceptée par Kolann le 14/12/2026).
pub const EBULLITION_CHAUDRON: f32 = 120.0;
/// Niveaux d'eau d'un chaudron.
pub const NIVEAUX_CHAUDRON: u8 = 3;

/// L'eau de pluie d'un chaudron reste pure tant de tics (deux jours de jeu, cahier §9.3), puis
/// croupit et compte comme de l'eau de lac.
pub const CROUPIT_PLUIE: i64 = 48_000;

/// L'eau d'un chaudron que le mod suit : sa provenance, le niveau où il l'a vue et, pour une eau
/// de pluie, le tic du calendrier où la pluie a commencé à la remplir. Un chaudron que le mod ne suit pas est
/// d'origine inconnue (seau, chaudron d'avant le mod). `niveau` 0 : niveau pas encore relu
/// (sauvegarde ancienne).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chaudron {
    pub provenance: Provenance,
    pub niveau: u8,
    pub pluie: Option<i64>,
}

impl Chaudron {
    /// Un chaudron vu à ce niveau sans qu'on sache d'où vient son eau.
    pub fn inconnu(niveau: u8) -> Chaudron {
        Chaudron { provenance: Provenance::Inconnue, niveau: niveau.min(NIVEAUX_CHAUDRON), pluie: None }
    }

    /// L'eau telle qu'elle est à `maintenant` (tics du calendrier) : une eau de pluie de plus de
    /// deux jours a croupi. Une date de pluie à venir (calendrier reculé, donnée retouchée) ne dit
    /// plus depuis quand l'eau attend : elle compte comme croupie, au lieu de rester pure pour
    /// toujours (P5-B-m4).
    /// Écart au cahier : elle croupit au même rythme par tous les temps, gelée ou au-dessus de
    /// 20 °C (dette notée dans `vault/13`).
    pub fn a_jour(self, maintenant: i64) -> Chaudron {
        match self.pluie {
            Some(_) if self.provenance != Provenance::Pure => Chaudron { pluie: None, ..self },
            Some(d) if maintenant < d || maintenant.saturating_sub(d) >= CROUPIT_PLUIE => {
                Chaudron { provenance: Provenance::Lac, pluie: None, ..self }
            }
            _ => self,
        }
    }

    /// Une bouteille de `p` versée : un chaudron vide prend cette eau, sinon elle se mélange.
    pub fn ajout(self, p: Provenance) -> Chaudron {
        let vide = self.niveau == 0;
        let provenance = if vide { p } else { melanger(self.provenance, p) };
        let pluie = if vide || provenance != Provenance::Pure { None } else { self.pluie };
        Chaudron { provenance, niveau: (self.niveau + 1).min(NIVEAUX_CHAUDRON), pluie }
    }

    /// La pluie ajoute un niveau : une eau pure, qui croupira dans deux jours.
    pub fn pluie(self, niveau: u8, maintenant: i64) -> Chaudron {
        let niveau = niveau.min(NIVEAUX_CHAUDRON);
        if self.niveau == 0 {
            return Chaudron { provenance: Provenance::Pure, niveau, pluie: Some(maintenant) };
        }
        let pluie = (self.provenance == Provenance::Pure).then(|| self.pluie.unwrap_or(maintenant));
        Chaudron { niveau, pluie, ..self }
    }

    /// Le niveau relu sur le bloc. Monté sans qu'une bouteille ni la pluie y aient versé (seau,
    /// distributeur, goutte de stalactite, autre mod), l'eau ajoutée est d'origine inconnue et se
    /// mélange ; descendu, on y a puisé. Un niveau 0 noté (pas encore relu) prend le niveau lu.
    pub fn relu(self, niveau: u8) -> Chaudron {
        let niveau = niveau.min(NIVEAUX_CHAUDRON);
        if self.niveau != 0 && niveau > self.niveau {
            Chaudron { niveau, ..self.ajout(Provenance::Inconnue) }
        } else {
            Chaudron { niveau, ..self }
        }
    }

    /// Le feu y fait-il quelque chose ? Pas à l'eau bouillie, ni à l'eau de mer, salée même
    /// bouillie (revue F1). L'eau de pluie, elle, bout : bouillie, elle ne croupit plus.
    pub fn a_chauffer(self) -> bool {
        self.pluie.is_some() || !matches!(self.provenance, Provenance::Pure | Provenance::Mer)
    }

    /// L'eau a bouilli.
    pub fn bouilli(self) -> Chaudron {
        if self.a_chauffer() {
            Chaudron { provenance: Provenance::Pure, pluie: None, ..self }
        } else {
            self
        }
    }

    /// Ce que dit le chaudron au clic à main nue.
    pub fn description(self) -> &'static str {
        match self.provenance {
            Provenance::Pure => "chaudron_potable",
            Provenance::Mer => "chaudron_mer",
            _ => "chaudron_a_bouillir",
        }
    }
}

/// Une seconde de feu de plus, sur `dt` secondes : la chauffe cumulée, bornée.
pub fn chauffer(chauffe: f32, dt: f32) -> f32 {
    if !chauffe.is_finite() || !dt.is_finite() {
        return 0.0;
    }
    (chauffe.max(0.0) + dt.max(0.0)).min(3_600.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUIR: Modele = Modele::Cuir;
    const ISO: Modele = Modele::Isotherme;

    #[test]
    fn un_melange_prend_la_pire_eau() {
        assert_eq!(melanger(Provenance::Pure, Provenance::Riviere), Provenance::Riviere);
        assert_eq!(melanger(Provenance::Marais, Provenance::Pure), Provenance::Marais);
        assert_eq!(melanger(Provenance::Riviere, Provenance::Marais), Provenance::Marais);
        assert_eq!(melanger(Provenance::Lac, Provenance::Mer), Provenance::Mer);
        assert_eq!(melanger(Provenance::Pure, Provenance::Pure), Provenance::Pure);
        // à rang égal, l'eau ajoutée l'emporte
        assert_eq!(melanger(Provenance::Lac, Provenance::Inconnue), Provenance::Inconnue);
    }

    #[test]
    fn une_gourde_se_remplit_se_boit_et_se_melange() {
        let g = Gourde::vide(CUIR);
        assert!(g.est_vide());
        let g = g.verser(Contenu::Eau(Provenance::Pure), 3).unwrap();
        assert_eq!(g.gorgees, 3);
        assert!(g.est_pleine());
        assert_eq!(g.verser(Contenu::Eau(Provenance::Pure), 1), Err("gourde_pleine"));
        let g = g.moins_une();
        assert_eq!(g.gorgees, 2);
        // eau brute ajoutée à l'eau pure : la pire des deux
        let g2 = g.verser(Contenu::Eau(Provenance::Lac), 1).unwrap();
        assert_eq!(g2.eau(), Some(Provenance::Lac));
        assert_eq!(g2.gorgees, 3);
        assert!(g.gatee_par(g2));
        let g = g2.moins(5);
        assert!(g.est_vide());
        assert_eq!(g.contenu, None);
    }

    #[test]
    fn seule_l_isotherme_garde_tisane_et_boisson_fraiche() {
        assert_eq!(Gourde::vide(CUIR).verser(Contenu::Tisane, 1), Err("isotherme_seule"));
        let iso = Gourde::vide(ISO).verser(Contenu::Tisane, 1).unwrap();
        assert_eq!(iso.contenu, Some(Contenu::Tisane));
        assert!(iso.verser(Contenu::Fraiche, 1).is_err());
        assert!(iso.verser(Contenu::Eau(Provenance::Pure), 1).is_err());
        assert_eq!(iso.verser(Contenu::Tisane, 1).unwrap().gorgees, 2);
        assert_eq!(ISO.capacite(), 5);
        assert_eq!(CUIR.capacite(), 3);
    }

    #[test]
    fn une_gourde_lue_n_est_jamais_impossible() {
        assert_eq!(Gourde::lue(ISO, Some(Contenu::Tisane), 99).gorgees, 5);
        assert!(Gourde::lue(ISO, Some(Contenu::Tisane), -4).est_vide());
        assert!(Gourde::lue(CUIR, None, 3).est_vide());
        // une tisane dans une gourde en cuir (objet fabriqué) : vide
        assert!(Gourde::lue(CUIR, Some(Contenu::Tisane), 2).est_vide());
        assert_eq!(Contenu::depuis_code("lac"), Some(Contenu::Eau(Provenance::Lac)));
        assert_eq!(Contenu::depuis_code("tisane"), Some(Contenu::Tisane));
        assert_eq!(Contenu::depuis_code("?"), None);
        for c in [Contenu::Tisane, Contenu::Fraiche, Contenu::Eau(Provenance::Marais)] {
            assert_eq!(Contenu::depuis_code(c.code()), Some(c));
        }
    }

    #[test]
    fn l_ordre_des_gestes_de_la_gourde() {
        let pleine_lac = Gourde::lue(CUIR, Some(Contenu::Eau(Provenance::Lac)), 3);
        let entamee_lac = pleine_lac.moins_une();
        let vide = Gourde::vide(CUIR);
        let ici = |source| Situation { source, ..Situation::default() };
        // vide : se remplit à toute source ; sans source, rien
        assert_eq!(geste(vide, ici(Some(Provenance::Marais))), Geste::Remplir(Provenance::Marais));
        assert_eq!(geste(vide, ici(None)), Geste::Vide);
        // entamée : se complète à la même eau, se boit devant une autre (revue F2)
        assert_eq!(geste(entamee_lac, ici(Some(Provenance::Lac))), Geste::Remplir(Provenance::Lac));
        assert_eq!(geste(entamee_lac, ici(Some(Provenance::Marais))), Geste::Boire);
        assert_eq!(geste(pleine_lac, ici(Some(Provenance::Lac))), Geste::Boire);
        // accroupi : vers le haut, on se verse l'eau dessus ; droit devant, on boit
        let haut = Situation { accroupi: true, regard_y: 0.9, ..Situation::default() };
        let devant = Situation { accroupi: true, regard_y: 0.1, ..Situation::default() };
        assert_eq!(geste(entamee_lac, haut), Geste::Asperger);
        assert_eq!(geste(entamee_lac, devant), Geste::Boire);
        assert_eq!(geste(vide, haut), Geste::Vide);
        let tisane = Gourde::lue(ISO, Some(Contenu::Tisane), 2);
        assert_eq!(geste(tisane, haut), Geste::Boire);
        assert_eq!(geste(entamee_lac, Situation { regard_y: f64::NAN, ..haut }), Geste::Boire);
        // accroupi, une bouteille dans l'autre main : on la verse
        let bouteille = Situation { bouteille_dans_l_autre_main: true, ..devant };
        assert_eq!(geste(vide, bouteille), Geste::Transvaser);
        // une pile : rien
        assert_eq!(geste(pleine_lac, Situation { pile: true, ..Situation::default() }), Geste::Pile);
    }

    #[test]
    fn verser_sur_soi_mouille_de_moitie_et_refroidit_sans_descendre_trop() {
        assert_eq!(mouillure_versee(0.0), 0.5);
        assert_eq!(mouillure_versee(0.8), 1.0);
        assert_eq!(mouillure_versee(f32::NAN), 0.5);
        assert_eq!(corps_apres_verse(37.0), 36.0);
        assert_eq!(corps_apres_verse(33.5), CORPS_PLANCHER_VERSE);
        assert_eq!(corps_apres_verse(32.0), 32.0);
    }

    #[test]
    fn une_tisane_refroidit_sauf_en_isotherme() {
        assert!(encore_efficace(None, 1000));
        assert!(encore_efficace(Some(1000 + EFFET_EN_BOUTEILLE), 1000));
        assert!(!encore_efficace(Some(1000), 1000));
        assert!(!encore_efficace(Some(0), 1000));
        // une date hostile ou trop lointaine : refroidie (revues F9, S1)
        assert!(!encore_efficace(Some(1_000_000), 5));
        assert!(!encore_efficace(Some(i64::MAX), i64::MIN));
        assert!(!encore_efficace(Some(i64::MIN), 0));
        // l'isotherme garde dix minutes, et la date la plus proche d'un mélange
        let v = effet_verse(ISO, Some(5000), None, 4000);
        assert!((4000 + EFFET_EN_ISOTHERME..4000 + EFFET_EN_ISOTHERME + MINUTE).contains(&v));
        assert!(encore_efficace(Some(v), 4000));
        assert_eq!(effet_verse(ISO, Some(3000), None, 4000), 0);
        assert_eq!(effet_verse(CUIR, None, None, 4000), 0);
        assert_eq!(effet_verse(ISO, None, Some(6000), 4000), 6000);
        assert_eq!(effet_verse(ISO, None, Some(0), 4000), 0);
        const { assert!(EFFET_EN_ISOTHERME > EFFET_EN_BOUTEILLE) };
    }

    #[test]
    fn deux_tisanes_de_la_meme_minute_portent_la_meme_date() {
        assert_eq!(date_en_bouteille(1_201), date_en_bouteille(2_399));
        assert_eq!(date_en_bouteille(0) % MINUTE, 0);
        assert!(date_en_bouteille(5_000) >= 5_000 + EFFET_EN_BOUTEILLE);
        assert!(encore_efficace(Some(date_en_bouteille(5_000)), 5_000));
        assert!(date_en_bouteille(i64::MAX) > 0);
    }

    #[test]
    fn le_filtre_rend_l_eau_pure_sauf_la_mer() {
        assert_eq!(filtrer(Provenance::Marais), Ok(Provenance::Pure));
        assert_eq!(filtrer(Provenance::Inconnue), Ok(Provenance::Pure));
        assert!(filtrer(Provenance::Mer).is_err());
        assert!(filtrer(Provenance::Pure).is_err());
    }

    #[test]
    fn ce_qui_fait_bouillir_l_eau() {
        assert!(chauffe_l_eau("minecraft:campfire", true));
        assert!(!chauffe_l_eau("minecraft:campfire", false));
        assert!(!chauffe_l_eau("minecraft:soul_campfire", true));
        assert!(!chauffe_l_eau("minecraft:soul_fire", true));
        assert!(chauffe_l_eau("minecraft:lava", false));
        assert!(chauffe_l_eau("minecraft:magma_block", false));
        assert!(chauffe_l_eau("minecraft:fire", false));
        assert!(!chauffe_l_eau("minecraft:stone", true));
    }

    #[test]
    fn la_bouilloire_fait_bouillir_des_une_eau_et_garde_la_provenance() {
        let (b, n) = Bouilloire::Vide.verser(Provenance::Riviere, 1).unwrap();
        assert_eq!((b, n), (Bouilloire::Eau(Provenance::Riviere, 1), 1));
        assert_eq!(b.a_chauffer(), Some(EBULLITION_BOUILLOIRE));
        let (b, _) = b.verser(Provenance::Marais, 1).unwrap();
        assert_eq!(b, Bouilloire::Eau(Provenance::Marais, 2));
        let (b, n) = b.verser(Provenance::Lac, 5).unwrap();
        assert_eq!((b, n), (Bouilloire::Eau(Provenance::Marais, 4), 2));
        assert_eq!(b.verser(Provenance::Lac, 1), Err("bouilloire_pleine"));
        assert_eq!(b.apres_chauffe(29.0), None);
        let b = b.apres_chauffe(30.0).unwrap();
        assert_eq!(b, Bouilloire::Eau(Provenance::Pure, 4));
        assert_eq!(b.a_chauffer(), None);
        assert_eq!(b.puiser(1), Some((Provenance::Pure, 1, Bouilloire::Eau(Provenance::Pure, 3))));
        assert_eq!(b.puiser(9), Some((Provenance::Pure, 4, Bouilloire::Vide)));
        // une eau brute versée rend tout brut, une eau pure garde l'eau bouillie
        let (b3, _) = Bouilloire::Eau(Provenance::Pure, 3).verser(Provenance::Riviere, 1).unwrap();
        assert_eq!(b3, Bouilloire::Eau(Provenance::Riviere, 4));
        let (b3, _) = Bouilloire::Eau(Provenance::Pure, 3).verser(Provenance::Pure, 1).unwrap();
        assert_eq!(b3, Bouilloire::Eau(Provenance::Pure, 4));
    }

    #[test]
    fn quatre_eaux_de_mer_donnent_un_sel_en_une_minute() {
        let mut b = Bouilloire::Vide;
        for _ in 0..3 {
            b = b.verser(Provenance::Mer, 1).unwrap().0;
        }
        // à moins de quatre, le feu n'y fait rien
        assert_eq!(b.a_chauffer(), None);
        // de l'eau douce versée dans l'eau de mer : de l'eau de mer
        assert_eq!(b.verser(Provenance::Lac, 1).unwrap().0, Bouilloire::Eau(Provenance::Mer, 4));
        let b = b.verser(Provenance::Mer, 1).unwrap().0;
        assert_eq!(b.apres_chauffe(59.0), None);
        let b = b.apres_chauffe(60.0).unwrap();
        assert_eq!(b, Bouilloire::Sel);
        assert_eq!(b.verser(Provenance::Mer, 1), Err("bouilloire_sel"));
        assert_eq!(b.puiser(1), None);
    }

    #[test]
    fn l_etat_du_bloc_se_relit_tel_qu_il_a_ete_ecrit() {
        let (contenus, niveaux) = Bouilloire::valeurs_des_proprietes();
        for b in [
            Bouilloire::Vide,
            Bouilloire::Eau(Provenance::Lac, 2),
            Bouilloire::Eau(Provenance::Mer, 4),
            Bouilloire::Eau(Provenance::Pure, 1),
            Bouilloire::Sel,
        ] {
            let (c, n) = b.proprietes();
            assert!(contenus.contains(&c) && niveaux.contains(&n.to_string().as_str()));
            assert_eq!(Bouilloire::lue(c, &n.to_string()), b);
        }
        assert_eq!(Bouilloire::lue("lac", "9"), Bouilloire::Eau(Provenance::Lac, 4));
        assert_eq!(Bouilloire::lue("lac", "x"), Bouilloire::Vide);
        assert_eq!(Bouilloire::lue("autre", "2"), Bouilloire::Vide);
        assert_eq!(Bouilloire::Eau(Provenance::Lac, 1).description().0, "bouilloire_a_bouillir_1");
        assert_eq!(Bouilloire::Eau(Provenance::Pure, 3).description(), ("bouilloire_potable", 3));
    }

    #[test]
    fn le_chaudron_garde_la_provenance_et_l_eau_de_mer_reste_salee() {
        let c = Chaudron::inconnu(0).ajout(Provenance::Riviere);
        assert_eq!(c, Chaudron { provenance: Provenance::Riviere, niveau: 1, pluie: None });
        assert!(c.a_chauffer());
        let c = c.bouilli();
        assert_eq!(c.provenance, Provenance::Pure);
        assert_eq!(c.description(), "chaudron_potable");
        // une eau pure versée garde l'eau bouillie ; une eau brute la gâte
        assert_eq!(c.ajout(Provenance::Pure).provenance, Provenance::Pure);
        assert_eq!(c.ajout(Provenance::Marais).provenance, Provenance::Marais);
        // l'eau de mer reste salée, même bouillie (revue F1)
        let mer = Chaudron::inconnu(0).ajout(Provenance::Mer);
        assert!(!mer.a_chauffer());
        assert_eq!(mer.bouilli().provenance, Provenance::Mer);
        // niveau monté sans bouteille (pluie, seau) : eau inconnue mêlée (revue S4)
        let c = Chaudron { provenance: Provenance::Pure, niveau: 2, pluie: None };
        assert_eq!(c.relu(3).provenance, Provenance::Inconnue);
        assert_eq!(c.relu(1), Chaudron { provenance: Provenance::Pure, niveau: 1, pluie: None });
        // niveau pas encore relu : pris tel quel
        assert_eq!(Chaudron { provenance: Provenance::Pure, niveau: 0, pluie: None }.relu(3).provenance, Provenance::Pure);
        assert_eq!(chauffer(119.0, 1.0), 120.0);
        assert_eq!(chauffer(f32::NAN, 1.0), 0.0);
        assert_eq!(chauffer(10.0, -5.0), 10.0);
    }

    #[test]
    fn l_eau_de_pluie_est_pure_deux_jours_puis_croupit() {
        let c = Chaudron::inconnu(0).pluie(1, 1_000);
        assert_eq!(c, Chaudron { provenance: Provenance::Pure, niveau: 1, pluie: Some(1_000) });
        // la pluie qui continue ne relance pas l'horloge
        let c = c.pluie(2, 5_000);
        assert_eq!(c.pluie, Some(1_000));
        assert_eq!(c.a_jour(1_000 + CROUPIT_PLUIE - 1).provenance, Provenance::Pure);
        let croupie = c.a_jour(1_000 + CROUPIT_PLUIE);
        assert_eq!((croupie.provenance, croupie.pluie), (Provenance::Lac, None));
        assert!(croupie.a_chauffer());
        // bouillie, elle ne croupit plus ; une pluie sur une eau brute la laisse brute
        assert!(c.a_chauffer());
        assert_eq!(c.bouilli().pluie, None);
        assert!(!c.bouilli().a_chauffer());
        let brute = Chaudron::inconnu(1).pluie(2, 0);
        assert_eq!((brute.provenance, brute.pluie), (Provenance::Inconnue, None));
        // une eau brute versée dans l'eau de pluie arrête l'horloge : l'eau est brute
        assert_eq!(c.ajout(Provenance::Riviere).pluie, None);
        assert_eq!(c.ajout(Provenance::Pure).pluie, Some(1_000));
        // une date de pluie à venir ne garde pas l'eau pure pour toujours (P5-B-m4)
        assert_eq!(c.a_jour(999).provenance, Provenance::Lac);
        assert_eq!(c.a_jour(i64::MIN).provenance, Provenance::Lac);
        assert_eq!(c.a_jour(1_000).provenance, Provenance::Pure);
    }
}
