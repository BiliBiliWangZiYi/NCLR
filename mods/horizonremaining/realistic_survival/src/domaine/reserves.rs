//! Réserves et élevage (lot E, 15/12/2026 ; cahier §10 B et §10 C) : la meule, le tonneau
//! (salaison, fromage), le séchoir, le râtelier et la litière. Règles pures : ce que chaque bloc
//! accepte, ce qu'il rend et quand.
//!
//! Le contenu d'un tonneau, d'un séchoir ou d'un râtelier est suivi par le mod (table par niveau,
//! gardée dans une pièce jointe) : le jeu ne fait pas tiquer ces blocs et ils n'ont pas de
//! bloc-entité. Les durées se comptent en tics du calendrier (`day_time` et décalage du calendrier,
//! la base des saisons) : la nuit dormie compte (A6).
//!
//! Un tonneau ou un séchoir garde l'identifiant exact de ce qu'on y met et l'âge du plus vieux
//! morceau : il rend le même objet, à son âge, et son produit en garde l'âge (A8, F5).

use super::conservation::TICS_PAR_JOUR;
use super::elevage::{Fourrage, est_du_grain, est_un_legume};
use super::saisons::Saison;
pub use super::sources::SOURCES;

/// Ce que donne la meule : un grain, une farine.
pub const FARINE: &str = "realistic_survival:flour";

/// Les grains que la meule moud : le blé, l'orge et le seigle.
pub fn moulu(id: &str) -> bool {
    matches!(id, "minecraft:wheat" | "realistic_survival:barley" | "realistic_survival:rye")
}

/// Ce que la clé d'un refus dit au joueur (`message.realistic_survival.<clé>`).
pub type Refus = &'static str;

// ---------------------------------------------------------------- sources

/// Ce qui se sale : la viande ou le poisson crus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sale {
    Viande,
    Poisson,
}

impl Sale {
    pub fn produit(self) -> &'static str {
        match self {
            Sale::Viande => "realistic_survival:salted_meat",
            Sale::Poisson => "realistic_survival:salted_fish",
        }
    }
}

/// Ce qui sèche : les fruits et la viande crue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seche {
    Fruit,
    Viande,
}

impl Seche {
    pub fn produit(self) -> &'static str {
        match self {
            Seche::Fruit => "realistic_survival:dried_fruit",
            Seche::Viande => "realistic_survival:jerky",
        }
    }
}

/// Un aliment cru que le tonneau sale ou que le séchoir sèche, et la faim que donne ce qu'il
/// devient : celle de l'aliment cuit d'origine pour la viande et le poisson, celle du fruit cru plus
/// un pour un fruit sec (E19 : fumer, saler ou sécher ne fait pas gagner de faim). La table est
/// écrite par `outils/contenu.py` (`src/domaine/sources.rs`), qui s'en sert aussi pour le fumoir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub id: &'static str,
    pub sale: Option<Sale>,
    pub seche: Option<Seche>,
    pub faim: u8,
    pub saturation: f32,
}

/// L'indice d'un aliment dans la table des sources.
pub fn source(id: &str) -> Option<u8> {
    SOURCES.iter().position(|s| s.id == id).and_then(|i| u8::try_from(i).ok())
}

/// La source d'indice `i` (une sauvegarde retouchée donne la première).
pub fn source_de(i: u8) -> &'static Source {
    SOURCES.get(i as usize).unwrap_or(&SOURCES[0])
}

// ---------------------------------------------------------------- tonneau

/// Affinage du fromage : 4 jours (cahier §10 C).
pub const AFFINAGE: i64 = 4 * TICS_PAR_JOUR as i64;
/// Salaison : un jour en saumure (proposé, le cahier ne le chiffre pas).
pub const SALAISON: i64 = TICS_PAR_JOUR as i64;
/// Seaux de lait au plus dans un tonneau.
pub const SEAUX_MAX: u8 = 4;
/// Fromages par seau de lait.
pub const FROMAGES_PAR_SEAU: u8 = 2;
/// Morceaux de viande ou de poisson au plus dans un tonneau.
pub const MORCEAUX_MAX: u8 = 16;
/// Morceaux salés par sel.
pub const MORCEAUX_PAR_SEL: u8 = 8;
pub const LAIT: &str = "minecraft:milk_bucket";
pub const FROMAGE: &str = "realistic_survival:cheese";

/// Le contenu d'un tonneau. `age` : l'âge, en jours, du plus vieux de ce qu'on y a mis.
/// `depuis` : le tic du calendrier où cet âge a été compté ; le lait et la viande crue qui attendent
/// leur sel vieillissent au tonneau comme ailleurs (revue de la passe 5, `vieilli`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tonneau {
    Vide,
    /// Du lait qui attend son sel.
    Lait { seaux: u8, age: f32, depuis: i64 },
    /// Le fromage s'affine depuis `debut`.
    Fromage { seaux: u8, debut: i64, age: f32 },
    /// Des morceaux crus (source `source`) qui attendent leur sel.
    Cru { source: u8, n: u8, age: f32, depuis: i64 },
    /// En saumure depuis `debut`.
    Salaison { source: u8, n: u8, debut: i64, age: f32 },
}

/// Le plus vieux de deux âges.
fn plus_vieux(a: f32, b: f32) -> f32 {
    super::conservation::age_lu(a).max(super::conservation::age_lu(b))
}

/// Date de comptage inconnue (réserve d'une version 2) : l'âge repart de la prochaine visite, sans
/// vieillir du temps passé.
pub const DEPUIS_INCONNU: i64 = i64::MIN;

impl Tonneau {
    /// Le lait ou la viande crue vieillis de `depuis` à `maintenant` (tics du calendrier), à `t` °C,
    /// comme dans un coffre sans la congélation (le tonneau ne garde pas les heures de froid). Une date
    /// inconnue ou à venir (horloge revenue en arrière) ne fait rien vieillir ; elle devient
    /// `maintenant`. Ce qui a commencé (fromage, saumure) ne change pas.
    pub fn vieilli(self, maintenant: i64, t: f32) -> Tonneau {
        let vieillir = |id: &str, age: f32, depuis: i64| {
            if depuis == DEPUIS_INCONNU || depuis > maintenant {
                return age;
            }
            let avant = super::conservation::Vieilli { age, ..super::conservation::Vieilli::FRAIS };
            let lieu = super::conservation::Lieu::inventaire(t);
            super::conservation::vieillir(id, avant, maintenant.saturating_sub(depuis), lieu).map_or(age, |v| v.age)
        };
        match self {
            Tonneau::Lait { seaux, age, depuis } => Tonneau::Lait { seaux, age: vieillir(LAIT, age, depuis), depuis: maintenant },
            Tonneau::Cru { source, n, age, depuis } => {
                Tonneau::Cru { source, n, age: vieillir(source_de(source).id, age, depuis), depuis: maintenant }
            }
            autre => autre,
        }
    }

    /// Un seau de lait versé, d'âge `age`, à `maintenant` : le tonneau doit être `vieilli` avant.
    pub fn verser_lait(self, age: f32, maintenant: i64) -> Result<Tonneau, Refus> {
        match self {
            Tonneau::Vide => Ok(Tonneau::Lait { seaux: 1, age: plus_vieux(age, 0.0), depuis: maintenant }),
            Tonneau::Lait { seaux, age: a, .. } if seaux < SEAUX_MAX => {
                Ok(Tonneau::Lait { seaux: seaux + 1, age: plus_vieux(a, age), depuis: maintenant })
            }
            Tonneau::Lait { .. } => Err("tonneau_plein"),
            _ => Err("tonneau_occupe"),
        }
    }

    /// Des morceaux crus de `id` ajoutés, au plus `offerts`, d'âge `age` : le tonneau et le nombre
    /// pris. Une seule source à la fois : le tonneau rend ce qu'on y a mis. À `maintenant` : le
    /// tonneau doit être `vieilli` avant.
    pub fn ajouter_cru(self, id: &str, offerts: u32, age: f32, maintenant: i64) -> Result<(Tonneau, u8), Refus> {
        let Some(s) = source(id).filter(|&i| source_de(i).sale.is_some()) else { return Err("tonneau_refuse") };
        let (deja, age_deja) = match self {
            Tonneau::Vide => (0, 0.0),
            Tonneau::Cru { source, n, age, .. } if source == s => (n, age),
            Tonneau::Cru { .. } => return Err("tonneau_autre_sorte"),
            _ => return Err("tonneau_occupe"),
        };
        let pris = (MORCEAUX_MAX - deja).min(offerts.min(u8::MAX as u32) as u8);
        if pris == 0 {
            return Err("tonneau_plein");
        }
        Ok((Tonneau::Cru { source: s, n: deja + pris, age: plus_vieux(age_deja, age), depuis: maintenant }, pris))
    }

    /// Le sel qu'il faut pour fermer le tonneau.
    pub fn sel_requis(self) -> u8 {
        match self {
            Tonneau::Lait { .. } => 1,
            Tonneau::Cru { n, .. } => n.div_ceil(MORCEAUX_PAR_SEL),
            _ => 0,
        }
    }

    /// Le sel ajouté, `offerts` en main : le tonneau se ferme et le temps part de `maintenant`.
    pub fn saler(self, offerts: u32, maintenant: i64) -> Result<(Tonneau, u8), Refus> {
        let requis = self.sel_requis();
        if requis == 0 {
            return Err(match self {
                Tonneau::Vide => "tonneau_rien_a_saler",
                _ => "tonneau_deja_sale",
            });
        }
        if offerts < requis as u32 {
            return Err("tonneau_pas_assez_de_sel");
        }
        let apres = match self {
            Tonneau::Lait { seaux, age, .. } => Tonneau::Fromage { seaux, debut: maintenant, age },
            Tonneau::Cru { source, n, age, .. } => Tonneau::Salaison { source, n, debut: maintenant, age },
            autre => autre,
        };
        Ok((apres, requis))
    }

    /// Ce qu'on reprend d'un tonneau qui n'a pas commencé (accroupi, main vide ; un seau vide pour
    /// le lait) : l'objet, le nombre, son âge, et le tonneau après. `None` s'il n'y a rien à reprendre.
    pub fn reprendre(self) -> Option<((&'static str, u32, f32), Tonneau)> {
        match self {
            Tonneau::Cru { source, n, age, .. } => Some(((source_de(source).id, n as u32, age), Tonneau::Vide)),
            Tonneau::Lait { seaux, age, depuis } => {
                let apres = if seaux > 1 { Tonneau::Lait { seaux: seaux - 1, age, depuis } } else { Tonneau::Vide };
                Some(((LAIT, 1, age), apres))
            }
            _ => None,
        }
    }

    /// Tics qui restent avant la fin, ou `None` si rien n'est en route. Une date à venir (horloge
    /// revenue en arrière) recommence le temps du début, sans rien donner d'avance.
    pub fn restant(self, maintenant: i64) -> Option<i64> {
        let (debut, duree) = match self {
            Tonneau::Fromage { debut, .. } => (debut, AFFINAGE),
            Tonneau::Salaison { debut, .. } => (debut, SALAISON),
            _ => return None,
        };
        let passe = maintenant.saturating_sub(debut).clamp(0, duree);
        Some(duree - passe)
    }

    /// Ce que le tonneau rend à la main nue, s'il a fini : le produit, le nombre, son âge et la
    /// source (pour sa faim).
    pub fn pret(self, maintenant: i64) -> Option<Rendu> {
        if self.restant(maintenant) != Some(0) {
            return None;
        }
        match self {
            Tonneau::Fromage { seaux, age, .. } => {
                Some(Rendu { id: FROMAGE, n: seaux as u32 * FROMAGES_PAR_SEAU as u32, age, source: None })
            }
            Tonneau::Salaison { source, n, age, .. } => {
                let produit = source_de(source).sale.map_or(Sale::Viande.produit(), Sale::produit);
                Some(Rendu { id: produit, n: n as u32, age, source: Some(source) })
            }
            _ => None,
        }
    }

    /// Ce que rend un tonneau cassé : le produit s'il a fini, sinon ce qu'on y a mis (le lait est
    /// perdu, le sel aussi).
    pub fn casse(self, maintenant: i64) -> Option<Rendu> {
        if let Some(p) = self.pret(maintenant) {
            return Some(p);
        }
        match self {
            Tonneau::Cru { source, n, age, .. } | Tonneau::Salaison { source, n, age, .. } => {
                Some(Rendu { id: source_de(source).id, n: n as u32, age, source: None })
            }
            _ => None,
        }
    }

    /// L'état visible du bloc (E5).
    pub fn etat(self, maintenant: i64) -> &'static str {
        match self {
            Tonneau::Vide => "vide",
            Tonneau::Lait { .. } | Tonneau::Cru { .. } => "rempli",
            _ if self.pret(maintenant).is_some() => "pret",
            _ => "travail",
        }
    }
}

/// Ce qu'un bloc rend : l'objet, le nombre, son âge (jours) et, pour un produit fait d'une source,
/// la source dont il garde la faim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rendu {
    pub id: &'static str,
    pub n: u32,
    pub age: f32,
    pub source: Option<u8>,
}

// ---------------------------------------------------------------- séchoir

/// Temps au sec qu'il faut pour sécher : un jour de jeu (proposé).
pub const SECHAGE: u32 = TICS_PAR_JOUR as u32;
/// Morceaux au plus sur un séchoir.
pub const SUR_LE_SECHOIR: u8 = 8;
/// Au-dessus de cette humidité du biome, l'hiver est humide : rien ne sèche (cahier §10 C).
pub const HUMIDITE_HIVER_HUMIDE: f32 = 0.5;

/// La dimension, pour le séchoir (A9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lieu {
    Overworld,
    /// L'air du Nether est sec : tout y sèche.
    Nether,
    /// Le vide de l'End ne sèche rien.
    End,
}

/// Pourquoi rien ne sèche (une clé de message par cause, E10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouille {
    Toit,
    Pluie,
    HiverHumide,
    End,
}

impl Mouille {
    pub fn cle(self) -> &'static str {
        match self {
            Mouille::Toit => "sechoir_toit",
            Mouille::Pluie => "sechoir_pluie",
            Mouille::HiverHumide => "sechoir_hiver",
            Mouille::End => "sechoir_end",
        }
    }
}

/// Ce qui empêche de sécher ici, ou `None` s'il fait sec : à l'air libre (le ciel au-dessus), sans
/// pluie, et pas en hiver dans un biome humide ; toujours dans le Nether, jamais dans l'End.
pub fn mouille(lieu: Lieu, ciel: bool, pluie: bool, saison: Saison, humidite: f32) -> Option<Mouille> {
    match lieu {
        Lieu::Nether => None,
        Lieu::End => Some(Mouille::End),
        Lieu::Overworld if !ciel => Some(Mouille::Toit),
        Lieu::Overworld if pluie => Some(Mouille::Pluie),
        Lieu::Overworld if saison == Saison::Hiver && humidite.is_finite() && humidite >= HUMIDITE_HIVER_HUMIDE => {
            Some(Mouille::HiverHumide)
        }
        Lieu::Overworld => None,
    }
}

/// Le contenu d'un séchoir : `seche` tics passés au sec, `age` celui du plus vieux morceau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sechoir {
    pub source: u8,
    pub n: u8,
    pub seche: u32,
    pub age: f32,
}

impl Sechoir {
    /// Des morceaux de `id` posés sur le séchoir `deja` (vide : `None`), au plus `offerts`.
    pub fn poser(deja: Option<Sechoir>, id: &str, offerts: u32, age: f32) -> Result<(Sechoir, u8), Refus> {
        let Some(s) = source(id).filter(|&i| source_de(i).seche.is_some()) else { return Err("sechoir_refuse") };
        let (n, age_deja) = match deja {
            None => (0, 0.0),
            Some(d) if d.source == s && d.seche == 0 => (d.n, d.age),
            Some(d) if d.source == s => return Err("sechoir_en_cours"),
            Some(_) => return Err("sechoir_autre_sorte"),
        };
        let pris = (SUR_LE_SECHOIR - n).min(offerts.min(u8::MAX as u32) as u8);
        if pris == 0 {
            return Err("sechoir_plein");
        }
        Ok((Sechoir { source: s, n: n + pris, seche: 0, age: plus_vieux(age_deja, age) }, pris))
    }

    /// `tics` passés par un temps sec ou non.
    pub fn passer(self, tics: u32, sec: bool) -> Sechoir {
        if !sec {
            return self;
        }
        Sechoir { seche: self.seche.saturating_add(tics).min(SECHAGE), ..self }
    }

    pub fn fini(self) -> bool {
        self.seche >= SECHAGE
    }

    /// Ce que rend le séchoir à la main nue ou cassé : le produit s'il a fini, sinon le frais, tel
    /// qu'on l'a posé.
    pub fn rendu(self) -> Rendu {
        let s = source_de(self.source);
        match s.seche {
            Some(sorte) if self.fini() => Rendu { id: sorte.produit(), n: self.n as u32, age: self.age, source: Some(self.source) },
            _ => Rendu { id: s.id, n: self.n as u32, age: self.age, source: None },
        }
    }

    /// L'état visible du bloc (E5).
    pub fn etat(self) -> &'static str {
        if self.fini() { "sec" } else { "frais" }
    }
}

// ---------------------------------------------------------------- râtelier

/// Balles de foin au plus dans un râtelier.
pub const BALLES_MAX: f32 = 8.0;
/// Grains ou légumes au plus dans un râtelier.
pub const GRAINS_MAX: u8 = 64;
/// Une balle nourrit 4 bêtes pendant 4 jours (cahier §10 B) : 1/16 de balle par bête et par jour.
pub const BALLE_PAR_BETE_JOUR: f32 = 1.0 / 16.0;
/// Une bête qui a mangé au râtelier ou à la main est nourrie pour un jour.
pub const REPAS: i64 = TICS_PAR_JOUR as i64;
/// Le râtelier nourrit les bêtes à 8 blocs (cahier §10 B), sur 3 blocs de haut de part et d'autre.
pub const PORTEE_RATELIER: i32 = 8;
pub const PORTEE_RATELIER_HAUT: i32 = 3;
/// Une bête à 16 blocs d'un râtelier ou d'une litière est une bête d'élevage (A1) dans une étable
/// (A3).
pub const PORTEE_ETABLE: i32 = 16;

/// Le grain et les légumes qu'un râtelier peut tenir, par indice.
const GRAINS: &[&str] = &[
    "minecraft:wheat_seeds",
    "minecraft:melon_seeds",
    "minecraft:pumpkin_seeds",
    "minecraft:beetroot_seeds",
    "minecraft:torchflower_seeds",
    "minecraft:pitcher_pod",
    "realistic_survival:barley_seeds",
    "realistic_survival:rye_seeds",
];
const LEGUMES: &[&str] = &["minecraft:carrot", "minecraft:potato", "minecraft:beetroot"];
pub const BALLE: &str = "minecraft:hay_block";

/// Un râtelier : du foin pour les herbivores, une sorte de grain pour les poules et une sorte de
/// légume pour les cochons et les lapins (A1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratelier {
    pub foin: f32,
    pub grain: u8,
    pub sorte_grain: u8,
    pub legumes: u8,
    pub sorte_legume: u8,
}

impl Default for Ratelier {
    fn default() -> Self {
        Ratelier { foin: 0.0, grain: 0, sorte_grain: 0, legumes: 0, sorte_legume: 0 }
    }
}

/// Ce qui se met au râtelier.
pub fn va_au_ratelier(id: &str) -> bool {
    id == BALLE || GRAINS.contains(&id) || LEGUMES.contains(&id)
}

impl Ratelier {
    fn foin_lu(self) -> f32 {
        if self.foin.is_finite() { self.foin.clamp(0.0, BALLES_MAX) } else { 0.0 }
    }

    /// `offerts` objets `id` ajoutés : le râtelier et le nombre pris.
    pub fn remplir(self, id: &str, offerts: u32) -> Result<(Ratelier, u32), Refus> {
        let offerts = offerts.min(u8::MAX as u32) as u8;
        if id == BALLE {
            let place = (BALLES_MAX - self.foin_lu()).floor().max(0.0) as u8;
            let pris = place.min(offerts);
            if pris == 0 {
                return Err("ratelier_plein");
            }
            return Ok((Ratelier { foin: self.foin_lu() + pris as f32, ..self }, pris as u32));
        }
        let (liste, n, sorte) = if GRAINS.contains(&id) {
            (GRAINS, self.grain, self.sorte_grain)
        } else if LEGUMES.contains(&id) {
            (LEGUMES, self.legumes, self.sorte_legume)
        } else {
            return Err("ratelier_refuse");
        };
        let i = liste.iter().position(|g| *g == id).unwrap_or(0) as u8;
        if n > 0 && i != sorte {
            return Err("ratelier_autre_sorte");
        }
        let pris = (GRAINS_MAX - n.min(GRAINS_MAX)).min(offerts);
        if pris == 0 {
            return Err("ratelier_plein");
        }
        let apres = if liste == GRAINS {
            Ratelier { grain: n + pris, sorte_grain: i, ..self }
        } else {
            Ratelier { legumes: n + pris, sorte_legume: i, ..self }
        };
        Ok((apres, pris as u32))
    }

    /// Une bête qui mange `fourrage` prend son repas d'un jour : le râtelier après, ou `None` s'il n'a
    /// pas ce qu'elle mange.
    pub fn manger(self, fourrage: Fourrage) -> Option<Ratelier> {
        match fourrage {
            Fourrage::Foin if self.foin_lu() > 0.0 => {
                Some(Ratelier { foin: (self.foin_lu() - BALLE_PAR_BETE_JOUR).max(0.0), ..self })
            }
            Fourrage::Grain if self.grain > 0 => Some(Ratelier { grain: self.grain - 1, ..self }),
            Fourrage::Legumes if self.legumes > 0 => Some(Ratelier { legumes: self.legumes - 1, ..self }),
            _ => None,
        }
    }

    pub fn vide(self) -> bool {
        self.foin_lu() <= 0.0 && self.grain == 0 && self.legumes == 0
    }

    /// Le niveau de foin visible, de 0 à 4 (E5).
    pub fn niveau(self) -> u8 {
        let f = self.foin_lu();
        if f <= 0.0 && self.grain == 0 && self.legumes == 0 {
            0
        } else {
            ((f / BALLES_MAX * 4.0).ceil() as u8).clamp(1, 4)
        }
    }

    /// Ce que rend un râtelier cassé : les balles entières, le grain et les légumes.
    pub fn rendu(self) -> Vec<Rendu> {
        let mut v = Vec::new();
        let balles = self.foin_lu().floor() as u32;
        if balles > 0 {
            v.push(Rendu { id: BALLE, n: balles, age: 0.0, source: None });
        }
        if self.grain > 0 {
            v.push(Rendu { id: GRAINS.get(self.sorte_grain as usize).copied().unwrap_or(GRAINS[0]), n: self.grain as u32, age: 0.0, source: None });
        }
        if self.legumes > 0 {
            v.push(Rendu {
                id: LEGUMES.get(self.sorte_legume as usize).copied().unwrap_or(LEGUMES[0]),
                n: self.legumes as u32,
                age: 0.0,
                source: None,
            });
        }
        v
    }
}

/// La bête en `bete` est-elle à portée du râtelier en `r` ?
pub fn a_portee(r: [i32; 3], bete: [i32; 3]) -> bool {
    (r[0] - bete[0]).abs() <= PORTEE_RATELIER
        && (r[2] - bete[2]).abs() <= PORTEE_RATELIER
        && (r[1] - bete[1]).abs() <= PORTEE_RATELIER_HAUT
}

/// La bête en `bete` est-elle à 16 blocs d'un râtelier ou d'une litière en `r` (étable, A1 et A3) ?
pub fn dans_l_etable(r: [i32; 3], bete: [i32; 3]) -> bool {
    (0..3).all(|i| (r[i] - bete[i]).abs() <= PORTEE_ETABLE)
}

/// Le grain, les légumes ou le foin vont-ils à l'espèce ? Pour l'aide des messages.
pub fn mange_au_ratelier(fourrage: Fourrage, id: &str) -> bool {
    match fourrage {
        Fourrage::Foin => id == BALLE,
        Fourrage::Grain => est_du_grain(id),
        Fourrage::Legumes => est_un_legume(id),
        Fourrage::Aucun => false,
    }
}

// ---------------------------------------------------------------- suivi et sauvegarde

/// Ce que le mod suit pour un bloc de réserve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reserve {
    Tonneau(Tonneau),
    Sechoir(Sechoir),
    Ratelier(Ratelier),
    /// Une litière posée : son emplacement seul, pour savoir où sont les étables (A1, A3).
    Litiere,
}

impl Reserve {
    /// Une réserve sans contenu quitte la table (F10) ; la litière y reste, elle marque l'étable.
    pub fn vide(self) -> bool {
        match self {
            Reserve::Tonneau(t) => t == Tonneau::Vide,
            Reserve::Ratelier(r) => r.vide(),
            Reserve::Sechoir(_) | Reserve::Litiere => false,
        }
    }

    /// Compte-t-elle dans le quota de réserves du chunk (la litière a le sien) ?
    pub fn est_litiere(self) -> bool {
        self == Reserve::Litiere
    }
}

/// Une réserve écrite en nombres pour la pièce jointe : sorte, deux petits nombres, une date et une
/// valeur. Relue par `depuis_nombres`, bornée : une sauvegarde retouchée ne casse rien.
pub type Nombres = (u8, u8, u8, i64, f32);

/// Version du format des nombres (2 : sources exactes et âges, lot E après revue ; 3 : la date de
/// comptage du lait et de la viande crue, revue de la passe 5). Une version 2 se relit par
/// `depuis_nombres_v2`.
pub const VERSION_RESERVES: i64 = 3;

fn age_borne(f: f32) -> f32 {
    super::conservation::age_lu(f)
}

fn source_bornee(b: u8) -> u8 {
    if (b as usize) < SOURCES.len() { b } else { 0 }
}

impl Reserve {
    pub fn vers_nombres(self) -> Nombres {
        match self {
            Reserve::Tonneau(t) => match t {
                Tonneau::Vide => (0, 0, 0, 0, 0.0),
                Tonneau::Lait { seaux, age, depuis } => (1, seaux, 0, depuis, age),
                Tonneau::Fromage { seaux, debut, age } => (2, seaux, 0, debut, age),
                Tonneau::Cru { source, n, age, depuis } => (3, n, source, depuis, age),
                Tonneau::Salaison { source, n, debut, age } => (4, n, source, debut, age),
            },
            Reserve::Sechoir(s) => (5, s.n, s.source, s.seche as i64, s.age),
            Reserve::Ratelier(r) => (6, r.grain, r.legumes, ((r.sorte_grain as i64) << 8) | r.sorte_legume as i64, r.foin),
            Reserve::Litiere => (7, 0, 0, 0, 0.0),
        }
    }

    /// La réserve dont la date de comptage est inconnue (`DEPUIS_INCONNU`) prend `maintenant` : le
    /// lait et la viande crue d'une version 2 vieillissent à partir de là.
    pub fn datee(self, maintenant: i64) -> Reserve {
        match self {
            Reserve::Tonneau(Tonneau::Lait { seaux, age, depuis: DEPUIS_INCONNU }) => {
                Reserve::Tonneau(Tonneau::Lait { seaux, age, depuis: maintenant })
            }
            Reserve::Tonneau(Tonneau::Cru { source, n, age, depuis: DEPUIS_INCONNU }) => {
                Reserve::Tonneau(Tonneau::Cru { source, n, age, depuis: maintenant })
            }
            autre => autre,
        }
    }

    /// Une réserve écrite en version 2 : le lait et la viande crue n'avaient pas de date (le champ
    /// valait 0) ; ils repartent de la prochaine visite.
    pub fn depuis_nombres_v2((sorte, a, b, d, f): Nombres) -> Option<Reserve> {
        let d = if matches!(sorte, 1 | 3) { DEPUIS_INCONNU } else { d };
        Reserve::depuis_nombres((sorte, a, b, d, f))
    }

    pub fn depuis_nombres((sorte, a, b, d, f): Nombres) -> Option<Reserve> {
        let seaux = a.clamp(1, SEAUX_MAX);
        let n = a.clamp(1, MORCEAUX_MAX);
        let age = age_borne(f);
        let source = source_bornee(b);
        Some(match sorte {
            0 => Reserve::Tonneau(Tonneau::Vide),
            1 => Reserve::Tonneau(Tonneau::Lait { seaux, age, depuis: d }),
            2 => Reserve::Tonneau(Tonneau::Fromage { seaux, debut: d, age }),
            3 => Reserve::Tonneau(Tonneau::Cru { source, n, age, depuis: d }),
            4 => Reserve::Tonneau(Tonneau::Salaison { source, n, debut: d, age }),
            5 => Reserve::Sechoir(Sechoir { source, n: a.clamp(1, SUR_LE_SECHOIR), seche: d.clamp(0, SECHAGE as i64) as u32, age }),
            6 => Reserve::Ratelier(Ratelier {
                foin: if f.is_finite() { f.clamp(0.0, BALLES_MAX) } else { 0.0 },
                grain: a.min(GRAINS_MAX),
                legumes: b.min(GRAINS_MAX),
                sorte_grain: (((d >> 8) & 0xff) as u8).min(GRAINS.len() as u8 - 1),
                sorte_legume: ((d & 0xff) as u8).min(LEGUMES.len() as u8 - 1),
            }),
            7 => Reserve::Litiere,
            _ => return None,
        })
    }
}

/// Réserves au plus par chunk (tonneaux, séchoirs, râteliers garnis), et litières au plus par chunk
/// (S6) : au-delà, un nouveau bloc est refusé avec un message, et le journal le dit une fois.
pub const QUOTA_PAR_CHUNK: usize = 64;
pub const QUOTA_LITIERES_PAR_CHUNK: usize = 256;

/// Le chunk d'une position.
pub fn chunk_de(p: [i32; 3]) -> [i32; 2] {
    [p[0] >> 4, p[2] >> 4]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_meule_moud_les_trois_cereales() {
        assert!(moulu("minecraft:wheat") && moulu("realistic_survival:barley") && moulu("realistic_survival:rye"));
        assert!(!moulu("minecraft:wheat_seeds"));
    }

    #[test]
    fn le_fromage_s_affine_quatre_jours() {
        let t = Tonneau::Vide.verser_lait(0.5, 0).unwrap().verser_lait(1.0, 0).unwrap();
        assert_eq!(t, Tonneau::Lait { seaux: 2, age: 1.0, depuis: 0 });
        assert_eq!(t.etat(0), "rempli");
        assert_eq!(t.saler(0, 100), Err("tonneau_pas_assez_de_sel"));
        let (f, sel) = t.saler(5, 100).unwrap();
        assert_eq!(sel, 1);
        assert_eq!(f.etat(100), "travail");
        assert_eq!(f.verser_lait(0.0, 0), Err("tonneau_occupe"));
        assert_eq!(f.saler(1, 100), Err("tonneau_deja_sale"));
        assert_eq!(f.pret(100 + AFFINAGE - 1), None);
        assert_eq!(f.restant(100 + AFFINAGE / 2), Some(AFFINAGE / 2));
        assert_eq!(f.pret(100 + AFFINAGE), Some(Rendu { id: FROMAGE, n: 4, age: 1.0, source: None }));
        assert_eq!(f.etat(100 + AFFINAGE), "pret");
        // Cassé en route : le lait est perdu.
        assert_eq!(f.casse(200), None);
        // Horloge revenue en arrière : rien d'avance.
        assert_eq!(f.restant(0), Some(AFFINAGE));
        let mut plein = Tonneau::Vide;
        for _ in 0..SEAUX_MAX {
            plein = plein.verser_lait(0.0, 0).unwrap();
        }
        assert_eq!(plein.verser_lait(0.0, 0), Err("tonneau_plein"));
    }

    #[test]
    fn la_salaison_garde_la_source_et_l_age() {
        let (t, pris) = Tonneau::Vide.ajouter_cru("minecraft:chicken", 20, 0.4, 0).unwrap();
        let poulet = source("minecraft:chicken").unwrap();
        assert_eq!((t, pris), (Tonneau::Cru { source: poulet, n: 16, age: 0.4, depuis: 0 }, 16));
        assert_eq!(t.ajouter_cru("minecraft:chicken", 1, 0.0, 0), Err("tonneau_plein"));
        // Une seule source à la fois : le tonneau rend ce qu'on y a mis.
        assert_eq!(t.ajouter_cru("minecraft:beef", 1, 0.0, 0), Err("tonneau_autre_sorte"));
        assert_eq!(Tonneau::Vide.ajouter_cru("minecraft:apple", 1, 0.0, 0), Err("tonneau_refuse"));
        assert_eq!(t.sel_requis(), 2);
        assert_eq!(t.saler(1, 0), Err("tonneau_pas_assez_de_sel"));
        let (s, sel) = t.saler(3, 0).unwrap();
        assert_eq!(sel, 2);
        assert_eq!(s.casse(10), Some(Rendu { id: "minecraft:chicken", n: 16, age: 0.4, source: None }));
        assert_eq!(
            s.pret(SALAISON),
            Some(Rendu { id: "realistic_survival:salted_meat", n: 16, age: 0.4, source: Some(poulet) })
        );
        let (p, _) = Tonneau::Vide.ajouter_cru("minecraft:cod", 3, 0.0, 0).unwrap();
        assert_eq!(p.sel_requis(), 1);
        assert_eq!(p.saler(1, 0).unwrap().0.pret(SALAISON).unwrap().id, "realistic_survival:salted_fish");
        assert_eq!(Tonneau::Vide.saler(4, 0), Err("tonneau_rien_a_saler"));
    }

    #[test]
    fn le_lait_et_la_viande_vieillissent_au_tonneau() {
        // Revue de la passe 5 : un tonneau sans sel n'est pas un réfrigérateur.
        let lait = Tonneau::Vide.verser_lait(0.2, 0).unwrap();
        let trente_jours = 30 * TICS_PAR_JOUR as i64;
        let Tonneau::Lait { age, depuis, .. } = lait.vieilli(trente_jours, 20.0) else { panic!() };
        assert!(age > 10.0, "{age}");
        assert_eq!(depuis, trente_jours);
        // Au froid, il vieillit moins vite qu'à 20 °C.
        let Tonneau::Lait { age: froid, .. } = lait.vieilli(trente_jours, 2.0) else { panic!() };
        assert!(froid < age);
        // Une date inconnue (version 2) ou à venir ne fait rien vieillir.
        let ancien = Tonneau::Lait { seaux: 1, age: 0.2, depuis: DEPUIS_INCONNU };
        assert_eq!(ancien.vieilli(trente_jours, 20.0), Tonneau::Lait { seaux: 1, age: 0.2, depuis: trente_jours });
        assert_eq!(lait.vieilli(-5, 20.0), Tonneau::Lait { seaux: 1, age: 0.2, depuis: -5 });
        let (cru, _) = Tonneau::Vide.ajouter_cru("minecraft:beef", 2, 0.0, 0).unwrap();
        assert!(matches!(cru.vieilli(trente_jours, 20.0), Tonneau::Cru { age, .. } if age > 1.0));
        // Ce qui a commencé ne change pas.
        let f = Tonneau::Fromage { seaux: 1, debut: 0, age: 0.2 };
        assert_eq!(f.vieilli(trente_jours, 20.0), f);
        // Datée au chargement, elle vieillit ensuite.
        let lait_v2 = Reserve::Tonneau(Tonneau::Lait { seaux: 1, age: 0.5, depuis: DEPUIS_INCONNU });
        assert_eq!(lait_v2.datee(77), Reserve::Tonneau(Tonneau::Lait { seaux: 1, age: 0.5, depuis: 77 }));
        let date = Reserve::Tonneau(Tonneau::Lait { seaux: 1, age: 0.5, depuis: 5 });
        assert_eq!(date.datee(77), date);
        // Vieillir en deux fois ou en une revient au même : pas de double compte.
        let deux_fois = lait.vieilli(1_000, 20.0).vieilli(trente_jours, 20.0);
        let Tonneau::Lait { age: a2, .. } = deux_fois else { panic!() };
        assert!((a2 - age).abs() < 1e-3, "{a2} {age}");
        // Une réserve de version 2 relue : le lait et la viande crue ont une date inconnue.
        assert_eq!(
            Reserve::depuis_nombres_v2((1, 1, 0, 0, 0.5)),
            Some(Reserve::Tonneau(Tonneau::Lait { seaux: 1, age: 0.5, depuis: DEPUIS_INCONNU }))
        );
        assert_eq!(
            Reserve::depuis_nombres_v2((2, 1, 0, 99, 0.5)),
            Some(Reserve::Tonneau(Tonneau::Fromage { seaux: 1, debut: 99, age: 0.5 }))
        );
    }

    #[test]
    fn on_reprend_ce_qui_n_a_pas_commence() {
        let (t, _) = Tonneau::Vide.ajouter_cru("minecraft:beef", 5, 1.2, 0).unwrap();
        assert_eq!(t.reprendre(), Some((("minecraft:beef", 5, 1.2), Tonneau::Vide)));
        let lait = Tonneau::Vide.verser_lait(0.3, 0).unwrap().verser_lait(0.3, 0).unwrap();
        assert_eq!(lait.reprendre(), Some(((LAIT, 1, 0.3), Tonneau::Lait { seaux: 1, age: 0.3, depuis: 0 })));
        let (sale, _) = t.saler(1, 0).unwrap();
        assert_eq!(sale.reprendre(), None);
    }

    #[test]
    fn la_faim_d_un_produit_ne_depasse_pas_sa_source_cuite() {
        // E19 : chaque produit garde la faim de l'aliment cuit d'origine, ou du fruit cru plus un.
        let faim = |id| source_de(source(id).unwrap()).faim;
        assert_eq!(faim("minecraft:beef"), 8);
        assert_eq!(faim("minecraft:chicken"), 6);
        assert_eq!(faim("minecraft:rabbit"), 5);
        assert_eq!(faim("minecraft:apple"), 5);
        assert!(SOURCES.iter().all(|s| s.faim <= 8 && s.saturation <= 12.8));
        assert!(SOURCES.iter().all(|s| s.sale.is_some() || s.seche.is_some()));
    }

    #[test]
    fn le_sechoir_ne_seche_que_par_temps_sec() {
        assert_eq!(mouille(Lieu::Overworld, true, false, Saison::Ete, 0.9), None);
        assert_eq!(mouille(Lieu::Overworld, true, true, Saison::Ete, 0.0), Some(Mouille::Pluie));
        assert_eq!(mouille(Lieu::Overworld, false, false, Saison::Ete, 0.0), Some(Mouille::Toit));
        assert_eq!(mouille(Lieu::Overworld, true, false, Saison::Hiver, 0.8), Some(Mouille::HiverHumide));
        assert_eq!(mouille(Lieu::Overworld, true, false, Saison::Hiver, 0.0), None);
        // Le Nether sèche toujours, l'End jamais (A9).
        assert_eq!(mouille(Lieu::Nether, false, true, Saison::Hiver, 1.0), None);
        assert_eq!(mouille(Lieu::End, true, false, Saison::Ete, 0.0), Some(Mouille::End));
        let (s, pris) = Sechoir::poser(None, "minecraft:mutton", 3, 0.7).unwrap();
        assert_eq!(pris, 3);
        let s = s.passer(SECHAGE / 2, true).passer(SECHAGE, false);
        assert!(!s.fini());
        assert_eq!(s.rendu(), Rendu { id: "minecraft:mutton", n: 3, age: 0.7, source: None });
        assert_eq!(Sechoir::poser(Some(s), "minecraft:mutton", 1, 0.0), Err("sechoir_en_cours"));
        assert_eq!(Sechoir::poser(Some(s), "minecraft:apple", 1, 0.0), Err("sechoir_autre_sorte"));
        assert_eq!(Sechoir::poser(None, "minecraft:cod", 1, 0.0), Err("sechoir_refuse"));
        let s = s.passer(SECHAGE, true);
        assert!(s.fini());
        assert_eq!(s.etat(), "sec");
        assert_eq!(s.rendu().id, "realistic_survival:jerky");
        assert_eq!(s.rendu().source, source("minecraft:mutton"));
    }

    #[test]
    fn le_ratelier_nourrit_chaque_espece_de_son_fourrage() {
        let (r, pris) = Ratelier::default().remplir(BALLE, 20).unwrap();
        assert_eq!((r.foin, pris), (BALLES_MAX, 8));
        assert_eq!(r.remplir(BALLE, 1), Err("ratelier_plein"));
        let (r, _) = r.remplir("minecraft:wheat_seeds", 10).unwrap();
        assert_eq!(r.remplir("minecraft:melon_seeds", 1), Err("ratelier_autre_sorte"));
        assert_eq!(r.remplir("minecraft:stone", 1), Err("ratelier_refuse"));
        // Une balle nourrit 4 bêtes 4 jours.
        let mut f = Ratelier { foin: 1.0, ..Ratelier::default() };
        for _ in 0..16 {
            f = f.manger(Fourrage::Foin).unwrap();
        }
        assert!(f.vide());
        assert_eq!(f.manger(Fourrage::Foin), None);
        // Les poules prennent le grain, les cochons attendent des légumes.
        assert_eq!(r.manger(Fourrage::Grain).unwrap().grain, 9);
        assert_eq!(r.manger(Fourrage::Legumes), None);
        assert_eq!(r.niveau(), 4);
        assert_eq!(Ratelier::default().niveau(), 0);
        assert_eq!(r.rendu().len(), 2);
        assert!(a_portee([0, 64, 0], [8, 66, -8]));
        assert!(!a_portee([0, 64, 0], [9, 64, 0]));
        assert!(!a_portee([0, 64, 0], [0, 68, 0]));
        assert!(dans_l_etable([0, 64, 0], [16, 60, -16]) && !dans_l_etable([0, 64, 0], [17, 64, 0]));
    }

    #[test]
    fn une_reserve_se_relit_telle_qu_ecrite_et_bornee() {
        let r = Ratelier { foin: 2.5, grain: 3, sorte_grain: 2, legumes: 5, sorte_legume: 1 };
        for res in [
            Reserve::Tonneau(Tonneau::Vide),
            Reserve::Tonneau(Tonneau::Lait { seaux: 3, age: 0.5, depuis: 7_000 }),
            Reserve::Tonneau(Tonneau::Fromage { seaux: 2, debut: 12_345, age: 1.0 }),
            Reserve::Tonneau(Tonneau::Cru { source: 3, n: 5, age: 2.0, depuis: DEPUIS_INCONNU }),
            Reserve::Tonneau(Tonneau::Salaison { source: 1, n: 9, debut: -4, age: 0.0 }),
            Reserve::Sechoir(Sechoir { source: 2, n: 2, seche: 500, age: 0.25 }),
            Reserve::Ratelier(r),
            Reserve::Litiere,
        ] {
            assert_eq!(Reserve::depuis_nombres(res.vers_nombres()), Some(res));
        }
        assert_eq!(Reserve::depuis_nombres((9, 0, 0, 0, 0.0)), None);
        assert_eq!(Reserve::depuis_nombres((6, 0, 0, 0, f32::NAN)), Some(Reserve::Ratelier(Ratelier::default())));
        assert_eq!(Reserve::depuis_nombres((1, 200, 0, 0, f32::NAN)), Some(Reserve::Tonneau(Tonneau::Lait { seaux: SEAUX_MAX, age: 0.0, depuis: 0 })));
        assert_eq!(
            Reserve::depuis_nombres((5, 1, 250, i64::MAX, -3.0)),
            Some(Reserve::Sechoir(Sechoir { source: 0, n: 1, seche: SECHAGE, age: 0.0 }))
        );
        assert!(Reserve::Tonneau(Tonneau::Vide).vide() && Reserve::Ratelier(Ratelier::default()).vide());
        assert!(!Reserve::Litiere.vide() && Reserve::Litiere.est_litiere());
        assert_eq!(chunk_de([-1, 0, 17]), [-1, 1]);
    }
}
