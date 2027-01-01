//! La qualité de l'air (§8.4 de la conception, lot C du 15/12/2026).
//!
//! Une seule valeur, l'air, de 0 à 100 %. À découvert, c'est l'air du lieu (profondeur, grottes
//! luxuriantes, plantes proches, biomes du Nether, End). Dans une pièce close, l'air suit un bilan
//! que la simulation thermique tient par pièce (`thermique::Zone::pas_air`) : les feux et les
//! occupants le vident, les plantes éclairées le refont, les grilles d'aération et la fuite lente
//! des murs le ramènent vers celui du dehors.
//!
//! Ce module ne connaît pas le jeu : il dit ce que vaut un lieu, ce que l'air fait au joueur et
//! comment le masque, le scaphandre et la bouteille d'air s'en mêlent. Ce que chaque bloc fait à
//! l'air est dans la table unique des blocs (`thermique::source_du_nom`), avec sa chaleur.

// ---------------------------------------------------------------- les blocs

/// Ce qu'un bloc fait à l'air de la pièce qu'il touche, par minute et pour 100 blocs d'air (§8.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Souffle {
    Rien,
    /// Un feu qui brûle l'air : feu de camp -6, four -2, torche ou bougie -0,2. `etouffe` : sous
    /// 30 % d'air, il s'éteint et ne brûle plus l'air (tous, sauf le feu posé sur un bloc).
    Feu { conso: f32, etouffe: bool },
    /// Une cheminée ou un poêle allumé. La cheminée sans conduit vers le ciel fume comme un feu de
    /// camp (`sans_conduit`) ; le poêle ne fume pas (`sans_conduit` = 0). Les deux s'étouffent.
    Foyer { sans_conduit: f32 },
    /// Une plante qui refait l'air quand elle est éclairée (lumière 7 ou plus).
    Plante { production: f32 },
    /// Une grille d'aération (grille de cuivre, barreaux, trappe ouverte) : entre la pièce et l'air
    /// libre, elle ramène l'air vers celui du dehors.
    Grille,
}

/// Un feu de camp vide l'air d'une pièce de 100 blocs de 6 % par minute.
pub const CONSO_FEU_DE_CAMP: f32 = -6.0;
/// Chaque joueur ou animal qui respire.
pub const CONSO_OCCUPANT: f32 = -0.3;
/// Sous ce seuil d'air, feux de camp, torches, bougies, fours et foyers s'éteignent.
pub const SEUIL_FEUX: f32 = 30.0;
/// Une grille d'aération ramène 10 % de l'écart avec le dehors par minute.
pub const PART_GRILLE: f32 = 0.10;
/// Toute pièce close fuit lentement par ses murs : 2 % de l'écart avec le dehors par minute
/// (choix de Claude du 15/12/2026, revue E5 : une maison fermée ne s'empoisonne pas toute seule).
pub const FUITE: f32 = 0.02;
/// Les plantes ne refont l'air qu'à cette lumière au moins.
pub const LUMIERE_PLANTES: i32 = 7;
/// Une pièce close pour l'air ne dépasse pas ce volume (§8.1) : au-delà, c'est l'air du lieu.
pub const VOLUME_PIECE_MAX: u32 = 1000;

/// Les grilles d'aération qui sont des blocs pleins : les grilles de cuivre du jeu, oxydées ou
/// cirées (Kolann, 14/12/2026 : pas de bloc neuf), et les barreaux (revue F8). La trappe ouverte
/// en est une aussi ; elle se reconnaît à son état (`thermique::bloc_du_nom`).
pub fn est_grille(nom: &str) -> bool {
    nom.ends_with("copper_grate") || nom.ends_with("_bars")
}

// ---------------------------------------------------------------- le lieu

/// Où l'on respire, pour l'air du lieu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monde {
    /// Le monde normal (et toute dimension d'un autre mod).
    Surface,
    Nether,
    End,
}

impl Monde {
    /// D'après l'identifiant de la dimension (`minecraft:the_nether`).
    pub fn de_la_dimension(id: &str) -> Monde {
        match id {
            "minecraft:the_nether" => Monde::Nether,
            "minecraft:the_end" => Monde::End,
            _ => Monde::Surface,
        }
    }
}

/// Une plante proche (mousse, azalée, baies lumineuses, fleur de spores, 4 blocs au plus) ajoute
/// 3 % à l'air du lieu, jusqu'à 30 %.
pub const PLANTES_LIEU_PAR_BLOC: f32 = 3.0;
pub const PLANTES_LIEU_MAX: f32 = 30.0;
/// Rayon du comptage des plantes autour de la tête.
pub const RAYON_PLANTES: i32 = 4;

/// L'air du lieu, à découvert (§8.4) : surface et grottes au-dessus de Y 0 à 100 % ; sous Y 0,
/// -1 % tous les 2 blocs ; une grotte luxuriante +30 % ; les plantes proches +3 % chacune ; le
/// Nether selon le biome ; l'End n'a pas d'air.
pub fn air_du_lieu(monde: Monde, biome: &str, y: i32, plantes: u32) -> f32 {
    let nom = biome.rsplit(':').next().unwrap_or(biome);
    let base = match monde {
        Monde::End => return 0.0,
        Monde::Nether => match nom {
            "crimson_forest" | "warped_forest" => 80.0,
            "basalt_deltas" => 45.0,
            // Désert du Nether, vallée des âmes, et tout biome du Nether d'un autre mod.
            _ => 65.0,
        },
        Monde::Surface => {
            let profondeur = if y < 0 { (y as f32 / 2.0).max(-100.0) } else { 0.0 };
            let luxuriante = if nom == "lush_caves" { 30.0 } else { 0.0 };
            100.0 + profondeur + luxuriante
        }
    };
    let plantes = (plantes as f32 * PLANTES_LIEU_PAR_BLOC).min(PLANTES_LIEU_MAX);
    (base + plantes).clamp(0.0, 100.0)
}

/// Pourquoi l'air manque : c'est ce qui dit si le masque filtrant sert, et quoi conseiller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// La fumée et l'haleine d'une pièce close.
    Fumee,
    /// Le soufre du Nether.
    Soufre,
    /// Le manque d'oxygène des profondeurs (grottes, galeries).
    Oxygene,
    /// L'End, qui n'a pas d'air du tout.
    Vide,
}

impl Cause {
    /// Dans une pièce close, c'est la fumée, sauf dans l'End où il n'y a rien à filtrer.
    pub fn ici(monde: Monde, dans_une_piece_close: bool) -> Cause {
        match (monde, dans_une_piece_close) {
            (Monde::End, _) => Cause::Vide,
            (_, true) => Cause::Fumee,
            (Monde::Nether, false) => Cause::Soufre,
            (Monde::Surface, false) => Cause::Oxygene,
        }
    }

    /// La clé du conseil qui suit l'annonce d'un stade (revue E8).
    pub fn conseil(self) -> &'static str {
        match self {
            Cause::Fumee => "conseil_fumee",
            Cause::Soufre => "conseil_soufre",
            Cause::Oxygene => "conseil_oxygene",
            Cause::Vide => "conseil_vide",
        }
    }
}

// ---------------------------------------------------------------- la pièce close

/// Ce qui pèse sur l'air d'une pièce, sommé par la simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bilan {
    /// Feux qui s'étouffent sous 30 % (feux de camp, torches, bougies, fours, foyers sans conduit),
    /// en %/min pour 100 blocs, négatif.
    pub feux: f32,
    /// Feux qui brûlent quel que soit l'air (le feu posé sur un bloc).
    pub feux_tenaces: f32,
    /// Plantes éclairées (%/min pour 100 blocs, positif).
    pub plantes: f32,
    /// Joueurs et animaux qui respirent.
    pub occupants: u32,
    /// Grilles d'aération entre la pièce et l'air libre.
    pub grilles: u32,
}

/// Nouvel air d'une pièce de `volume` blocs après `minutes`, l'air du dehors valant `dehors`.
/// Les apports se rapportent au volume : 100 blocs d'air prennent le chiffre du cahier, une pièce
/// deux fois plus grande en prend la moitié. Sous 30 %, les feux étouffés ne brûlent plus l'air.
/// La pièce fuit lentement vers le dehors (2 % de l'écart par minute), plus vite par ses grilles.
pub fn air_apres(air: f32, volume: u32, bilan: &Bilan, dehors: f32, minutes: f32) -> f32 {
    let dehors = if dehors.is_finite() { dehors.clamp(0.0, 100.0) } else { 100.0 };
    if !air.is_finite() {
        return dehors;
    }
    let air = air.clamp(0.0, 100.0);
    if !minutes.is_finite() || minutes <= 0.0 {
        return air;
    }
    let echelle = 100.0 / volume.max(1) as f32;
    let feux = if air >= SEUIL_FEUX { bilan.feux } else { 0.0 };
    let apports =
        (feux + bilan.feux_tenaces + bilan.plantes + bilan.occupants as f32 * CONSO_OCCUPANT) * echelle;
    // Chaque grille ramène 10 % de l'écart par minute ; ensemble, elles ne dépassent pas le dehors.
    let renouvellement = (bilan.grilles as f32 * PART_GRILLE + FUITE).min(1.0) * (dehors - air);
    let apres = air + (apports + renouvellement) * minutes;
    if apres.is_finite() { apres.clamp(0.0, 100.0) } else { air }
}

/// Une bouteille d'air ouverte dans une pièce close : +10 % pour 100 blocs d'air, en proportion de
/// ce qu'il lui reste.
pub fn apport_bouteille(volume: u32, part_restante: f32) -> f32 {
    if !part_restante.is_finite() {
        return 0.0;
    }
    10.0 * part_restante.clamp(0.0, 1.0) * 100.0 / volume.max(1) as f32
}

/// Au-dessus de cet air, ouvrir une bouteille dans la pièce la gâcherait : elle est refusée (E10).
pub const AIR_DEJA_BON: f32 = 95.0;

// ---------------------------------------------------------------- le joueur

/// Les stades de l'air respiré (§8.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stade {
    Bon,
    Lourd,
    Vicie,
    Asphyxie,
    PlusDAir,
}

/// Marge pour remonter d'un stade (revue E19) : un joueur qui monte et descend d'un bloc autour
/// du seuil n'entend pas l'annonce à chaque pas.
pub const MARGE_STADE: f32 = 2.0;

impl Stade {
    pub fn de(air: f32) -> Stade {
        match air {
            a if a >= 80.0 => Stade::Bon,
            a if a >= 60.0 => Stade::Lourd,
            a if a >= 40.0 => Stade::Vicie,
            a if a >= 20.0 => Stade::Asphyxie,
            _ => Stade::PlusDAir,
        }
    }

    /// Le stade avec une marge pour remonter : on descend dès le seuil franchi, on ne remonte
    /// qu'avec 2 % de plus que le seuil.
    pub fn avec_marge(air: f32, precedent: Stade) -> Stade {
        let nouveau = Stade::de(air);
        if nouveau < precedent && Stade::de(air - MARGE_STADE) >= precedent {
            precedent
        } else {
            nouveau
        }
    }

    /// Ce que dit la flamme d'une lanterne tenue en main (clé de message).
    pub fn flamme(self) -> &'static str {
        match self {
            Stade::Bon => "flamme_vive",
            Stade::Lourd => "flamme_pale",
            Stade::Vicie => "flamme_faible",
            Stade::Asphyxie | Stade::PlusDAir => "flamme_eteinte",
        }
    }

    /// La clé du message dit quand on entre dans ce stade, ou `None`. Le message prend en argument
    /// le conseil de la cause (`Cause::conseil`).
    pub fn annonce(self) -> Option<&'static str> {
        match self {
            Stade::Bon => None,
            Stade::Lourd => Some("air_lourd"),
            Stade::Vicie => Some("air_vicie"),
            Stade::Asphyxie => Some("air_asphyxie"),
            Stade::PlusDAir => Some("air_plus"),
        }
    }
}

/// Ce que l'air fait au joueur, d'après les effets du jeu de base (niveaux comptés à partir de 1 ;
/// 0 : pas d'effet).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effets {
    pub fatigue: u8,
    pub faiblesse: u8,
    pub lenteur: u8,
    /// Nausée par moments (4 secondes sur 10).
    pub nausee: bool,
    /// Obscurité par moments (4 secondes sur 10).
    pub obscurite: bool,
    pub sprint_interdit: bool,
    /// La régénération est deux fois plus lente.
    pub regeneration_ralentie: bool,
    /// La régénération est coupée.
    pub regeneration_coupee: bool,
    /// Un demi-cœur toutes les 4 s.
    pub degats: bool,
    /// La barre de bulles se vide comme sous l'eau, puis les dégâts.
    pub noyade: bool,
}

/// Les effets d'un stade. L'air lourd des profondeurs (manque d'oxygène) ne fatigue pas : le
/// mineur n'a pas de parade, il garde le message (choix de Claude du 15/12/2026, revue E7).
pub fn effets(stade: Stade, cause: Cause) -> Effets {
    let mut e = Effets::default();
    match stade {
        Stade::Bon => {}
        Stade::Lourd => {
            e.fatigue = if matches!(cause, Cause::Oxygene | Cause::Vide) { 0 } else { 1 };
            e.regeneration_ralentie = true;
        }
        Stade::Vicie => {
            e.faiblesse = 1;
            e.fatigue = 1;
            e.nausee = true;
            e.sprint_interdit = true;
            e.regeneration_ralentie = true;
        }
        Stade::Asphyxie | Stade::PlusDAir => {
            e.lenteur = 2;
            e.faiblesse = 2;
            e.obscurite = true;
            e.sprint_interdit = true;
            e.regeneration_coupee = true;
            e.degats = stade == Stade::Asphyxie;
            e.noyade = stade == Stade::PlusDAir;
        }
    }
    e
}

/// L'air que sent le corps suit l'air respiré d'au plus 100 % en 30 s, en montant comme en
/// descendant : les effets s'effacent en 30 s, et l'arrivée dans l'End laisse 30 s pour réagir
/// (revue E2).
pub const REMONTEE_PAR_SECONDE: f32 = 100.0 / 30.0;

pub fn air_senti(precedent: f32, respire: f32, secondes: f32) -> f32 {
    let respire = if respire.is_finite() { respire.clamp(0.0, 100.0) } else { 100.0 };
    if !precedent.is_finite() {
        return respire;
    }
    let pas = REMONTEE_PAR_SECONDE * secondes.max(0.0);
    respire.clamp(precedent - pas, precedent + pas)
}

/// Le masque filtrant donne 30 % d'air en plus contre la fumée et le soufre ; il ne donne pas
/// d'oxygène (grotte profonde, End, sous l'eau).
pub const GAIN_MASQUE: f32 = 30.0;

/// Le masque sert-il ici (et s'use-t-il) ? Seulement sous 80 % d'air (revue E15), pour une cause
/// qu'il filtre.
pub fn masque_utile(air: f32, cause: Cause) -> bool {
    air < 80.0 && matches!(cause, Cause::Fumee | Cause::Soufre)
}

/// L'air respiré avec ou sans masque en état de filtrer.
pub fn air_respire(air: f32, cause: Cause, masque: bool) -> f32 {
    if masque && masque_utile(air, cause) {
        (air + GAIN_MASQUE).min(100.0)
    } else {
        air
    }
}

/// Le charbon du masque s'use d'un point par minute de filtrage : soixante minutes (« 1 par heure
/// de jeu », §8.4), puis il faut le recharger. C'est son `minecraft:max_damage`.
pub const USURE_MASQUE: u32 = 60;
/// Secondes de filtrage par point d'usure du masque.
pub const SECONDES_PAR_POINT_DE_MASQUE: u32 = 60;
/// Le compteur de filtrage s'écrit dans le masque toutes les 10 s de filtrage (revue S8).
pub const ECRITURE_FILTRAGE: u32 = 10;

/// Une seconde de filtrage de plus : le nouveau compteur et l'usure à ajouter au masque.
pub fn filtrer(compteur: u32) -> (u32, u32) {
    let c = compteur.min(SECONDES_PAR_POINT_DE_MASQUE - 1) + 1;
    if c >= SECONDES_PAR_POINT_DE_MASQUE { (0, 1) } else { (c, 0) }
}

/// Une bouteille d'air dure 4 min de jeu : 240 secondes, son usure maximale.
pub const SECONDES_BOUTEILLE: u32 = 240;
/// L'alarme sonne quand il reste 20 % d'une bouteille, toutes bouteilles comptées.
pub const ALARME_BOUTEILLE: u32 = SECONDES_BOUTEILLE / 5;
/// Le scaphandre ne puise que sous 60 % d'air ou sous l'eau.
pub const SEUIL_SCAPHANDRE: f32 = 60.0;

/// Le casque de scaphandre puise-t-il dans sa bouteille ?
pub fn scaphandre_puise(air_respire: f32, sous_l_eau: bool) -> bool {
    sous_l_eau || air_respire < SEUIL_SCAPHANDRE
}

/// Secondes d'air prises à la bouteille pour une seconde de respiration : 1, ou 2/3 avec
/// l'enchantement Respiration (« allonge la bouteille d'une moitié »). `reste` : la part de
/// seconde accumulée d'avant ; renvoie les secondes à retirer maintenant et le nouveau reste.
pub fn puisage(respiration: bool, reste: f32) -> (u32, f32) {
    let part = if respiration { 2.0 / 3.0 } else { 1.0 };
    let total = if reste.is_finite() { reste.clamp(0.0, 1.0) } else { 0.0 } + part;
    let entier = total.floor();
    (entier as u32, total - entier)
}

/// Ce que donne le casque qui puise dans des bouteilles qui gardent `airs` secondes chacune
/// (revue F14) : `None` si aucune n'a d'air ; sinon la bouteille où prendre (la première non vide)
/// et l'air restant, toutes bouteilles comptées, une fois les `n` secondes prises.
pub fn puiser_dans(airs: &[u32], n: u32) -> Option<(usize, u32)> {
    let premiere = airs.iter().position(|a| *a > 0)?;
    let total: u32 = airs.iter().fold(0u32, |t, a| t.saturating_add(*a));
    Some((premiere, total.saturating_sub(n.min(airs[premiere]))))
}

/// La pompe à air remplit une bouteille en 20 coups de manivelle à la main...
pub const COUPS_POMPE: u32 = 20;
/// ... ou en 10 s sous un signal de redstone.
pub const SECONDES_POMPE: i64 = 10;

/// Secondes d'air qu'un coup de pompe ajoute.
pub const fn secondes_par_coup() -> u32 {
    SECONDES_BOUTEILLE / COUPS_POMPE
}

/// La pompe ne prend que l'air libre de la surface (revue F9) : dans le monde normal, à Y 0 ou
/// plus, à l'air pur, hors d'une pièce close.
pub fn pompe_remplit(monde: Monde, y: i32, air_du_lieu: f32, dans_une_piece_close: bool) -> bool {
    monde == Monde::Surface && y >= 0 && air_du_lieu >= 100.0 && !dans_une_piece_close
}

/// Une créature de ce type respire-t-elle l'air de la pièce (revue S6) ? Ni les supports d'armure,
/// ni les morts-vivants, ni les golems.
pub fn respire(type_id: &str) -> bool {
    let nom = type_id.rsplit(':').next().unwrap_or(type_id);
    !(nom.is_empty()
        || nom == "armor_stand"
        || nom.ends_with("golem")
        || nom.contains("zombie")
        || nom.contains("skeleton")
        || matches!(nom, "husk" | "drowned" | "zoglin" | "stray" | "bogged" | "phantom" | "wither" | "giant" | "parched"))
}

// ---------------------------------------------------------------- le sommeil et les bêtes

/// Ce que vaut le réveil après une nuit dans une pièce enfumée (§8.4, « la fumée endort »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveil {
    Bon,
    /// Sous 60 % : Nausée et Faiblesse pendant 2 min, et 2 cœurs de moins.
    Mal,
    /// Sous 40 % : réveil à un demi-cœur. En difficulté exigeante, on peut en mourir : le mod
    /// tranche que le dormeur ne se réveille pas quand il n'y a plus d'air (sous 20 %).
    Grave { mortel: bool },
}

/// Les « 2 cœurs de moins » d'un mauvais réveil : 4 points, quelle que soit la difficulté (F15).
pub const DEGATS_REVEIL: f32 = 4.0;

pub fn reveil(air: f32, exigeante: bool) -> Reveil {
    if air < 40.0 {
        Reveil::Grave { mortel: exigeante && air < 20.0 }
    } else if air < 60.0 {
        Reveil::Mal
    } else {
        Reveil::Bon
    }
}

/// Les animaux gardés dans une pièce sous 60 % prennent 20 de stress par jour (§10 B).
pub fn stress_par_jour(air: f32) -> f32 {
    if air < 60.0 { 20.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_air_du_lieu_suit_la_profondeur_les_plantes_et_les_mondes() {
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:plains", 70, 0), 100.0);
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:dripstone_caves", 10, 0), 100.0);
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:deep_dark", -32, 0), 84.0);
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:deep_dark", -64, 0), 68.0);
        // Grotte luxuriante : +30 % jusqu'à 100 %.
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:lush_caves", -40, 0), 100.0);
        // Plantes : +3 % chacune, +30 % au plus.
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:deep_dark", -64, 2), 74.0);
        assert_eq!(air_du_lieu(Monde::Surface, "minecraft:deep_dark", -64, 50), 98.0);
        assert_eq!(air_du_lieu(Monde::Nether, "minecraft:crimson_forest", 60, 0), 80.0);
        assert_eq!(air_du_lieu(Monde::Nether, "minecraft:nether_wastes", 60, 0), 65.0);
        assert_eq!(air_du_lieu(Monde::Nether, "minecraft:soul_sand_valley", 60, 0), 65.0);
        assert_eq!(air_du_lieu(Monde::Nether, "minecraft:basalt_deltas", 60, 0), 45.0);
        // L'End n'a pas d'air, même près de la mousse.
        assert_eq!(air_du_lieu(Monde::End, "minecraft:the_end", 60, 10), 0.0);
        assert_eq!(Monde::de_la_dimension("minecraft:the_end"), Monde::End);
        assert_eq!(Monde::de_la_dimension("autre:monde"), Monde::Surface);
    }

    #[test]
    fn un_feu_de_camp_vide_une_piece_de_cent_blocs_de_six_pour_cent_par_minute() {
        let feu = Bilan { feux: CONSO_FEU_DE_CAMP, ..Bilan::default() };
        // Dehors à l'air de la pièce : la fuite ne joue pas.
        assert!((air_apres(100.0, 100, &feu, 100.0, 1.0) - 94.0).abs() < 1e-4);
        // Une pièce deux fois plus grande perd deux fois moins vite.
        assert!((air_apres(100.0, 200, &feu, 100.0, 1.0) - 97.0).abs() < 1e-4);
        // Un occupant : -0,3 %, et la fuite rend 2 % de l'écart.
        let un = Bilan { occupants: 1, ..Bilan::default() };
        assert!((air_apres(80.0, 100, &un, 100.0, 1.0) - (80.0 - 0.3 + 0.02 * 20.0)).abs() < 1e-4);
        // L'air reste entre 0 et 100.
        let feu_tenace = Bilan { feux_tenaces: CONSO_FEU_DE_CAMP, ..Bilan::default() };
        assert_eq!(air_apres(2.0, 10, &feu_tenace, 0.0, 1.0), 0.0);
        let plantes = Bilan { plantes: 50.0, ..Bilan::default() };
        assert_eq!(air_apres(99.0, 10, &plantes, 0.0, 1.0), 100.0);
        // Une valeur folle ne passe pas.
        assert_eq!(air_apres(50.0, 100, &feu, 100.0, f32::NAN), 50.0);
    }

    #[test]
    fn une_piece_close_sans_rien_fuit_lentement_vers_le_dehors() {
        let rien = Bilan::default();
        assert!((air_apres(50.0, 100, &rien, 100.0, 1.0) - 51.0).abs() < 1e-4);
        assert!((air_apres(50.0, 100, &rien, 0.0, 1.0) - 49.0).abs() < 1e-4);
        assert_eq!(air_apres(80.0, 100, &rien, 80.0, 1.0), 80.0);
    }

    #[test]
    fn sous_trente_pour_cent_les_feux_etouffes_ne_brulent_plus_l_air() {
        let feu = Bilan { feux: CONSO_FEU_DE_CAMP, ..Bilan::default() };
        // À 29 %, le feu étouffé ne compte plus : seule la fuite joue.
        assert!((air_apres(29.0, 100, &feu, 100.0, 1.0) - (29.0 + 0.02 * 71.0)).abs() < 1e-4);
        // Une nuit minute par minute plafonne vers 30 % au lieu de vider la pièce.
        let mut a = 100.0;
        for _ in 0..20 {
            a = air_apres(a, 50, &feu, 100.0, 1.0);
        }
        assert!(a > 20.0 && a < 40.0, "{a}");
        // Le feu posé sur un bloc brûle toujours.
        let tenace = Bilan { feux_tenaces: CONSO_FEU_DE_CAMP, ..Bilan::default() };
        assert!(air_apres(29.0, 100, &tenace, 29.0, 1.0) < 29.0);
    }

    #[test]
    fn une_grille_ramene_l_air_vers_le_dehors() {
        let grille = Bilan { grilles: 1, ..Bilan::default() };
        // 10 % de l'écart par minute, plus la fuite de 2 %.
        assert!((air_apres(50.0, 100, &grille, 100.0, 1.0) - 56.0).abs() < 1e-4);
        // Dans l'End, la grille vide la base.
        assert!((air_apres(50.0, 100, &grille, 0.0, 1.0) - 44.0).abs() < 1e-4);
        // Un feu de camp et une grille : la pièce trouve un équilibre au-dessus de 30 %.
        let b = Bilan { feux: CONSO_FEU_DE_CAMP, grilles: 1, ..Bilan::default() };
        let mut a = 100.0;
        for _ in 0..600 {
            a = air_apres(a, 100, &b, 100.0, 1.0 / 6.0);
        }
        assert!((a - 50.0).abs() < 0.5, "{a}");
    }

    #[test]
    fn les_stades_et_leurs_effets() {
        assert_eq!(Stade::de(100.0), Stade::Bon);
        assert_eq!(Stade::de(80.0), Stade::Bon);
        assert_eq!(Stade::de(79.9), Stade::Lourd);
        assert_eq!(Stade::de(45.0), Stade::Vicie);
        assert_eq!(Stade::de(25.0), Stade::Asphyxie);
        assert_eq!(Stade::de(5.0), Stade::PlusDAir);
        assert_eq!(effets(Stade::Bon, Cause::Fumee), Effets::default());
        let lourd = effets(Stade::Lourd, Cause::Fumee);
        assert!(lourd.fatigue == 1 && lourd.regeneration_ralentie && !lourd.sprint_interdit);
        let vicie = effets(Stade::Vicie, Cause::Soufre);
        assert!(vicie.faiblesse == 1 && vicie.nausee && vicie.sprint_interdit);
        let asphyxie = effets(Stade::Asphyxie, Cause::Fumee);
        assert!(asphyxie.lenteur == 2 && asphyxie.faiblesse == 2 && asphyxie.degats && !asphyxie.noyade);
        assert!(effets(Stade::PlusDAir, Cause::Vide).noyade && !effets(Stade::PlusDAir, Cause::Vide).degats);
        assert_eq!(Stade::Lourd.flamme(), "flamme_pale");
        assert_eq!(Stade::PlusDAir.flamme(), "flamme_eteinte");
    }

    #[test]
    fn l_air_lourd_des_profondeurs_ne_fatigue_pas() {
        let e = effets(Stade::Lourd, Cause::Oxygene);
        assert_eq!(e.fatigue, 0);
        assert!(e.regeneration_ralentie);
        assert_eq!(effets(Stade::Lourd, Cause::Soufre).fatigue, 1);
        // Chaque cause a son conseil.
        let conseils = [Cause::Fumee, Cause::Soufre, Cause::Oxygene, Cause::Vide].map(Cause::conseil);
        assert!(conseils.iter().enumerate().all(|(i, c)| !conseils[..i].contains(c)));
    }

    #[test]
    fn on_ne_remonte_d_un_stade_qu_avec_deux_pour_cent_de_marge() {
        assert_eq!(Stade::avec_marge(79.0, Stade::Bon), Stade::Lourd);
        assert_eq!(Stade::avec_marge(80.5, Stade::Lourd), Stade::Lourd);
        assert_eq!(Stade::avec_marge(82.0, Stade::Lourd), Stade::Bon);
        assert_eq!(Stade::avec_marge(30.0, Stade::Bon), Stade::Asphyxie);
        assert_eq!(Stade::avec_marge(95.0, Stade::Vicie), Stade::Bon);
    }

    #[test]
    fn le_corps_suit_l_air_en_trente_secondes_dans_les_deux_sens() {
        // L'air tombe à zéro (arrivée dans l'End) : il faut 30 s pour le sentir tout entier.
        let mut a: f32 = 100.0;
        let mut s = 0;
        while a > 0.0 {
            a = air_senti(a, 0.0, 1.0);
            s += 1;
        }
        assert_eq!(s, 30);
        // Il revient : le corps remonte en 30 s au plus.
        let mut a = 0.0;
        let mut s = 0;
        while a < 100.0 {
            a = air_senti(a, 100.0, 1.0);
            s += 1;
        }
        assert_eq!(s, 30);
        assert_eq!(air_senti(f32::NAN, 70.0, 1.0), 70.0);
        assert_eq!(air_senti(50.0, f32::NAN, 1.0), 100.0f32.min(50.0 + REMONTEE_PAR_SECONDE));
    }

    #[test]
    fn le_masque_filtre_la_fumee_et_le_soufre_pas_le_manque_d_oxygene() {
        assert_eq!(air_respire(50.0, Cause::Fumee, true), 80.0);
        assert_eq!(air_respire(65.0, Cause::Soufre, true), 95.0);
        assert_eq!(air_respire(68.0, Cause::Oxygene, true), 68.0);
        assert_eq!(air_respire(10.0, Cause::Vide, true), 10.0);
        assert_eq!(air_respire(50.0, Cause::Fumee, false), 50.0);
        // Il ne s'use pas au bon air (forêt carmine, pièce à 90 %).
        assert!(!masque_utile(80.0, Cause::Soufre));
        assert!(!masque_utile(90.0, Cause::Fumee));
        assert!(masque_utile(79.0, Cause::Fumee));
        assert_eq!(Cause::ici(Monde::End, true), Cause::Vide);
        assert_eq!(Cause::ici(Monde::Nether, false), Cause::Soufre);
        assert_eq!(Cause::ici(Monde::Nether, true), Cause::Fumee);
        assert_eq!(Cause::ici(Monde::Surface, false), Cause::Oxygene);
        // Une minute de filtrage use le masque d'un point.
        let mut c = 0;
        let mut usure = 0;
        for _ in 0..120 {
            let (n, u) = filtrer(c);
            c = n;
            usure += u;
        }
        assert_eq!((c, usure), (0, 2));
        assert_eq!(filtrer(u32::MAX), (0, 1));
    }

    #[test]
    fn le_scaphandre_puise_sous_soixante_pour_cent_ou_sous_l_eau() {
        assert!(scaphandre_puise(59.0, false));
        assert!(!scaphandre_puise(60.0, false));
        assert!(scaphandre_puise(100.0, true));
        // Sans enchantement : une seconde par seconde ; avec Respiration, deux sur trois.
        assert_eq!(puisage(false, 0.0), (1, 0.0));
        let mut reste = 0.0;
        let mut total = 0;
        for _ in 0..30 {
            let (n, r) = puisage(true, reste);
            total += n;
            reste = r;
        }
        assert_eq!(total, 20);
        assert_eq!(puisage(false, f32::NAN).0, 1);
        // Une bouteille : 4 min ; 20 coups de pompe la remplissent.
        assert_eq!(SECONDES_BOUTEILLE, 240);
        assert_eq!(secondes_par_coup() * COUPS_POMPE, SECONDES_BOUTEILLE);
    }

    #[test]
    fn le_casque_ne_donne_pas_d_air_sans_bouteille_pleine() {
        // Revue F14 : une seconde à zéro seconde puisée (Respiration) ne vaut pas une bouteille.
        assert_eq!(puiser_dans(&[], 0), None);
        assert_eq!(puiser_dans(&[0, 0], 0), None);
        assert_eq!(puiser_dans(&[0, 30, 240], 1), Some((1, 269)));
        assert_eq!(puiser_dans(&[0, 30], 0), Some((1, 30)));
        assert_eq!(puiser_dans(&[1], 5), Some((0, 0)));
    }

    #[test]
    fn la_pompe_ne_prend_que_l_air_libre_de_la_surface() {
        assert!(pompe_remplit(Monde::Surface, 64, 100.0, false));
        // Grotte luxuriante sous Y 0 : l'air du lieu y vaut 100 %, la pompe refuse quand même.
        assert!(!pompe_remplit(Monde::Surface, -20, 100.0, false));
        assert!(!pompe_remplit(Monde::Surface, 64, 100.0, true));
        assert!(!pompe_remplit(Monde::Nether, 64, 100.0, false));
        assert!(!pompe_remplit(Monde::Surface, 64, 90.0, false));
    }

    #[test]
    fn une_bouteille_ouverte_emplit_la_piece() {
        assert!((apport_bouteille(100, 1.0) - 10.0).abs() < 1e-4);
        assert!((apport_bouteille(50, 1.0) - 20.0).abs() < 1e-4);
        assert!((apport_bouteille(100, 0.5) - 5.0).abs() < 1e-4);
        assert_eq!(apport_bouteille(100, -3.0), 0.0);
        assert_eq!(apport_bouteille(100, f32::NAN), 0.0);
        assert_eq!(apport_bouteille(100, f32::INFINITY), 0.0);
        // C3-m1 : `air_apres` ne propage jamais NaN.
        assert_eq!(air_apres(f32::NAN, 100, &Bilan::default(), 90.0, 1.0), 90.0);
        assert_eq!(air_apres(f32::NAN, 100, &Bilan::default(), f32::NAN, 1.0), 100.0);
        let bilan_nan = Bilan { feux: f32::NAN, ..Bilan::default() };
        assert_eq!(air_apres(80.0, 100, &bilan_nan, 100.0, 1.0), 80.0);
    }

    #[test]
    fn la_fumee_endort_et_stresse_les_betes() {
        assert_eq!(reveil(70.0, false), Reveil::Bon);
        assert_eq!(reveil(55.0, true), Reveil::Mal);
        assert_eq!(reveil(30.0, false), Reveil::Grave { mortel: false });
        assert_eq!(reveil(30.0, true), Reveil::Grave { mortel: false });
        assert_eq!(reveil(10.0, true), Reveil::Grave { mortel: true });
        assert_eq!(reveil(10.0, false), Reveil::Grave { mortel: false });
        assert_eq!(stress_par_jour(59.0), 20.0);
        assert_eq!(stress_par_jour(60.0), 0.0);
    }

    #[test]
    fn grilles_et_barreaux() {
        for g in ["copper_grate", "oxidized_copper_grate", "waxed_weathered_copper_grate", "iron_bars", "copper_bars"] {
            assert!(est_grille(g), "{g}");
        }
        assert!(!est_grille("copper_block"));
    }
}
