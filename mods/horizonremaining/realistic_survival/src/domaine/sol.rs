//! Le sol des saisons (lot « sol », accepté par Kolann le 15/12/2026) : « Il y a deux éléments pour
//! le sol. Neige et feuilles d'arbre. Pour l'hiver ou en dessous de 0 degrés. Le feuilles a
//! l'automne. »
//!
//! - **Neige** : la couche de neige du jeu (`minecraft:snow`, couches 1 à 8) se pose à découvert là
//!   où il neige (`climat::neige_ici` : air du mod sous +1 °C pendant une précipitation),
//!   s'épaissit avec la durée de la chute sur le chunk jusqu'à `COUCHES_MAX` (2 près d'une clôture),
//!   et fond au cumul de degrés au-dessus de 0 °C, plus vite au soleil et près d'un feu (§7.3).
//! - **Feuilles mortes** : la litière du jeu (`minecraft:leaf_litter`, 1 à 4 feuilles) se pose en
//!   automne sous le chêne, le bouleau, le chêne noir, le chêne pâle et l'érable, s'épaissit au fil
//!   de la saison, puis se décompose en hiver et au printemps, ou disparaît sous la neige.
//!
//! Chaque changement se rapporte au temps écoulé depuis la dernière visite de la colonne : une
//! colonne revue après une longue absence prend d'un coup l'état voulu pour la date et le climat, et
//! la vitesse ne dépend pas du nombre de joueurs (arbitrages C2 et C5).
//!
//! Ce module décide ; `jeu::sol` lit le monde et applique. Les noms de blocs sont des identifiants
//! complets (`minecraft:grass_block`).

use crate::domaine::saisons::{Date, Saison};

// ---------------------------------------------------------------------------------------- neige

/// Plafond des couches que le mod pose (« un plafond raisonnable, 3 ou 4 couches »). Une neige plus
/// épaisse a été posée par un joueur ou par le jeu : le mod n'y touche pas.
pub const COUCHES_MAX: u8 = 4;
/// Plafond près d'une clôture, d'un mur, d'un portillon ou d'une porte : une neige de 3 couches
/// laisserait une vache sauter l'enclos (arbitrage C3).
pub const COUCHES_PRES_D_UNE_CLOTURE: u8 = 2;
/// Une couche de plus tous les tant de tics de chute (5 minutes) : 1 couche dès le début, 4 au bout
/// d'un quart d'heure de neige.
pub const TICS_PAR_COUCHE: i64 = 6_000;
/// Degrés au-dessus de 0 °C multipliés par les tics qui font fondre une couche : une neige de quatre
/// couches tient un jour de jeu (24 000 tics) à +3 °C, à l'ombre et loin d'un feu (arbitrage C4).
pub const DEGRES_TICS_PAR_COUCHE: f32 = 18_000.0;
/// Le soleil au zénith double la fonte ; plus bas, moins (force du soleil, `climat::force_soleil`).
pub const FACTEUR_SOLEIL: f32 = 2.0;
/// La chaleur d'un feu, d'une cheminée ou d'un poêle proche (lumière de bloc à partir de
/// `LUMIERE_TIEDE`) triple la fonte.
pub const FACTEUR_FEU: f32 = 3.0;
pub const LUMIERE_TIEDE: u8 = 7;
/// La lumière d'un bloc (feu, torche, cheminée) fait fondre la neige au-dessus de ce niveau : la
/// règle du jeu (`SnowLayerBlock.randomTick`).
pub const LUMIERE_FONTE: u8 = 11;
/// La neige ne se pose pas où la lumière d'un bloc atteint ce niveau : la règle du jeu
/// (`Biome.shouldSnow`).
pub const LUMIERE_POSE: u8 = 10;
/// Au-delà de tant de tics sans visite (dix jours de jeu), l'écart compte comme dix jours : assez
/// pour que tout ait fondu, sans calcul démesuré.
const ECOULE_MAX: i64 = 240_000;
/// Une couche de neige de cette épaisseur porte une autre couche (règle du jeu).
const COUCHES_PLEINES: u8 = 8;

/// Les couches que donne une chute de neige qui dure depuis `tics` sur ce chunk : une dès le début,
/// puis une tous les `TICS_PAR_COUCHE`, jusqu'au plafond de la colonne.
pub fn couches_voulues(tics: i64, plafond: u8) -> u8 {
    let n = 1 + tics.max(0) / TICS_PAR_COUCHE;
    n.min(plafond.min(COUCHES_MAX) as i64) as u8
}

/// Le début de la chute de neige sur un chunk, d'après ce qu'il en gardait. Il ne neige pas ici :
/// aucun. Il y neigeait déjà : le même. Sinon, la neige a commencé au plus tôt avec la précipitation,
/// et pas avant la dernière visite du chunk, où il n'y neigeait pas encore (arbitrage C4, F6).
pub fn debut_de_chute(neige_ici: bool, deja: Option<i64>, debut_precipitation: i64, derniere_visite: Option<i64>) -> Option<i64> {
    if !neige_ici {
        return None;
    }
    deja.or(Some(derniere_visite.map_or(debut_precipitation, |v| v.max(debut_precipitation))))
}

/// Ce que le passage du mod fait d'une colonne.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colonne {
    /// Couches de neige en place (0 : pas de neige).
    pub couches: u8,
    /// Température de l'air au point (°C).
    pub t_amb: f32,
    /// Depuis combien de tics il neige sur ce chunk ; `None` : il n'y neige pas.
    pub chute: Option<i64>,
    /// Force du soleil sur la neige, 0 (ombre, nuit, précipitation) à 1 (zénith) : celle de
    /// `climat::force_soleil` là où `climat::soleil` dit qu'il donne.
    pub soleil: f32,
    /// Lumière des blocs au point, 0 à 15 (un feu, une torche, une cheminée allumée).
    pub lumiere_bloc: u8,
    /// Plafond de la colonne : `COUCHES_MAX`, ou `COUCHES_PRES_D_UNE_CLOTURE` près d'une clôture.
    pub plafond: u8,
}

/// Les couches perdues en `ecoule` tics : degrés au-dessus de 0 °C cumulés, jusqu'au double au soleil,
/// triplés près d'un feu. La part d'une couche entamée part avec la chance `tirage` (0 à 1) : en
/// moyenne, la fonte est juste.
pub fn couches_fondues(t_amb: f32, ecoule: i64, soleil: f32, lumiere_bloc: u8, tirage: f32) -> u8 {
    if !t_amb.is_finite() || t_amb <= 0.0 {
        return 0;
    }
    let force = if soleil.is_finite() { soleil.clamp(0.0, 1.0) } else { 0.0 };
    let mut facteur = 1.0 + (FACTEUR_SOLEIL - 1.0) * force;
    if lumiere_bloc >= LUMIERE_TIEDE {
        facteur *= FACTEUR_FEU;
    }
    let couches = t_amb * ecoule.clamp(0, ECOULE_MAX) as f32 * facteur / DEGRES_TICS_PAR_COUCHE;
    let entieres = couches.floor();
    let reste = couches - entieres;
    (entieres + (tirage < reste) as u8 as f32).min(u8::MAX as f32) as u8
}

/// Les couches de neige après le passage du mod, `ecoule` tics après le précédent (0 : la neige a
/// fondu, ou il n'y en a pas). Pendant une chute, les couches voulues par sa durée, jamais au-delà du
/// plafond, et jamais moins qu'en place. Hors d'une chute, la fonte au cumul de degrés. Près d'un feu
/// (lumière au-dessus de `LUMIERE_FONTE`), elle fond toute, par tout temps. Une neige plus épaisse
/// que `COUCHES_MAX` n'est pas au mod : elle reste.
pub fn neige_apres(c: &Colonne, ecoule: i64, tirage: f32) -> u8 {
    let n = c.couches;
    if n > COUCHES_MAX || !c.t_amb.is_finite() {
        return n;
    }
    if c.lumiere_bloc > LUMIERE_FONTE {
        return 0;
    }
    if let Some(depuis) = c.chute {
        if c.lumiere_bloc >= LUMIERE_POSE {
            return n;
        }
        return couches_voulues(depuis, c.plafond).max(n);
    }
    n.saturating_sub(couches_fondues(c.t_amb, ecoule, c.soleil, c.lumiere_bloc, tirage))
}

/// Les blocs du mod qui portent la neige comme un bloc du jeu (le sel gemme, une roche). Les autres
/// (foyers, réserves, terre paillée, voile, ombrière, cultures) ne la portent pas.
const DU_MOD_PORTEURS: [&str; 1] = ["realistic_survival:rock_salt_ore"];

/// Le bloc `dessous` porte-t-il une couche de neige ? La règle du jeu (`SnowLayerBlock.canSurvive`) :
/// ni glace, ni glace compactée, ni barrière ; le miel, le sable des âmes et la boue toujours ; une
/// neige de huit couches ; sinon un dessus plein (`dessus_plein`, lu dans le monde). Jamais une
/// culture, jamais le verre ni une vitre (arbitrage C10), jamais un bloc du mod sauf le sel gemme.
pub fn porte_la_neige(dessous: &str, dessus_plein: bool, couches_dessous: Option<u8>) -> bool {
    if crate::domaine::cultures::plage(dessous).is_some() || dessous.contains("glass") {
        return false;
    }
    if dessous.starts_with("realistic_survival:") {
        return DU_MOD_PORTEURS.contains(&dessous) && dessus_plein;
    }
    match dessous {
        "minecraft:ice" | "minecraft:packed_ice" | "minecraft:barrier" => false,
        "minecraft:honey_block" | "minecraft:soul_sand" | "minecraft:mud" => true,
        "minecraft:snow" => couches_dessous == Some(COUCHES_PLEINES),
        _ => dessus_plein,
    }
}

/// La neige du mod prend-elle la place de ce bloc ? L'air, l'herbe courte et la fougère, que le jeu
/// laisse remplacer (arbitrage C6). Jamais une fleur, une herbe haute ni une pousse : sur elles, la
/// neige ne se pose pas.
pub fn la_neige_remplace(nom: &str) -> bool {
    matches!(nom, "minecraft:air" | "minecraft:short_grass" | "minecraft:fern")
}

/// Le bloc fait-il clôture : clôture, mur, portillon, porte (arbitrage C3) ?
pub fn fait_cloture(nom: &str) -> bool {
    nom.ends_with("_fence") || nom.ends_with("_wall") || nom.ends_with("_fence_gate") || nom.ends_with("_door")
}

/// Un support naturel : une neige du jeu qui le couvre fond comme celle du mod (la neige d'un biome
/// enneigé fond l'été). Sur un autre support (planches, dalles), une neige que le mod n'a pas posée
/// est un décor : elle reste (arbitrage C7).
pub fn support_naturel(nom: &str) -> bool {
    matches!(
        nom,
        "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:podzol"
            | "minecraft:stone"
            | "minecraft:sand"
            | "minecraft:gravel"
            | "minecraft:snow_block"
            // Le sol d'une rive, d'un marais ou d'une montagne, les blocs et les troncs couchés de la
            // taïga : une neige du jeu y restait l'été (retour de la session des visuels, 16/12/2026).
            | "minecraft:red_sand"
            | "minecraft:clay"
            | "minecraft:mud"
            | "minecraft:rooted_dirt"
            | "minecraft:mycelium"
            | "minecraft:moss_block"
            | "minecraft:mossy_cobblestone"
            | "minecraft:granite"
            | "minecraft:diorite"
            | "minecraft:andesite"
            | "minecraft:tuff"
            | "minecraft:calcite"
            | "minecraft:deepslate"
    ) || nom.ends_with("_leaves")
        || (nom.ends_with("_log") && !nom.starts_with("minecraft:stripped_"))
}

/// Une neige de tant de couches peut-elle être celle du mod ? De 2 à `COUCHES_MAX` : une seule couche,
/// le jeu la tient pour de l'herbe enneigée ; plus épaisse, un joueur ou le jeu l'a posée.
pub fn couches_du_mod(couches: Option<u8>) -> bool {
    couches.is_some_and(|c| (2..=COUCHES_MAX).contains(&c))
}

/// L'herbe sous une neige reste-t-elle de l'herbe ? Le jeu ne la garde que sous une seule couche
/// (`SpreadingSnowyDirtBlock.canBeGrass`) : sous la neige du mod (2 à `COUCHES_MAX` couches), une
/// plaine entière deviendrait de la terre, et l'herbe ne repousserait plus faute de voisine. Le mod
/// la garde là où il pose sa neige : sous le ciel (`ciel`), directement ou à travers la cime d'un
/// feuillu (`ciel_par_le_feuillage`). Sous une couche, le jeu la garde lui-même ; ailleurs (neige
/// épaisse, sous un toit), le jeu décide (arbitrage C12).
pub fn herbe_gardee_sous(couches: Option<u8>, ciel: bool) -> bool {
    ciel && couches_du_mod(couches)
}

/// Blocs lus au plus au-dessus d'une neige au sol pour trouver le ciel à travers un arbre : plus que
/// la cime d'un grand chêne ou d'un chêne noir, les plus hauts des feuillus sous lesquels le mod
/// neige. Au-delà, ou au ras du haut du monde, le jeu décide.
pub const HAUTEUR_VERS_LE_CIEL: usize = 32;

/// La neige au sol est-elle sous la cime d'un feuillu de la nature, à découvert au-dessus ? C'est là
/// que le mod pose sa neige sous les arbres (revue E2) : la lumière du ciel y est sous 15, le
/// feuillage l'atténue. En montant (`au_dessus`, de bas en haut à partir du bloc au-dessus de la
/// neige, `None` pour un bloc illisible), on ne traverse que l'air, le feuillage de la nature, le
/// bois d'un arbre, la liane, la mousse pendante et la neige posée sur une branche
/// (`traverse_vers_le_sol`), jusqu'à un air qui voit le ciel, et l'on y a traversé un feuillage
/// caduc (`feuillage_caduc`). Un toit, un feuillage posé par un joueur, une charpente de bûches sans
/// feuillu, un bloc illisible ou plus de `HAUTEUR_VERS_LE_CIEL` blocs : non, le jeu décide.
///
/// `voit_le_ciel(k)` lit la lumière du ciel au `k`-ième bloc (15 : rien au-dessus ne l'arrête ni ne
/// l'atténue). Elle n'est demandée que pour le premier air au-dessus d'un bloc : une lumière de 15
/// descend dans l'air sans perte, le premier air d'une suite la voit si un autre la voit. Le premier
/// air au-dessus de la neige n'est jamais demandé : l'appelant le sait sous 15.
pub fn ciel_par_le_feuillage<'a>(
    au_dessus: impl IntoIterator<Item = Option<AuDessus<'a>>>,
    mut voit_le_ciel: impl FnMut(usize) -> bool,
) -> bool {
    let mut feuillu = false;
    // Un bloc qui n'est pas de l'air depuis le dernier air.
    let mut bloc = false;
    for (k, b) in au_dessus.into_iter().take(HAUTEUR_VERS_LE_CIEL).enumerate() {
        let Some(b) = b else { return false };
        if b.air {
            if std::mem::take(&mut bloc) && voit_le_ciel(k) {
                return feuillu;
            }
            continue;
        }
        bloc = true;
        if b.nom.ends_with("_leaves") {
            if b.persistant {
                return false;
            }
            feuillu |= feuillage_caduc(b.nom);
        } else if !traverse_vers_le_sol(b.nom) {
            return false;
        }
    }
    false
}

/// Une bête d'herbage (vache, mouton, cochon, poule, cheval) peut-elle apparaître sur une neige du
/// mod ? Le jeu ne la fait naître que sur l'herbe : sous 2 à `COUCHES_MAX` couches, il ne la voit plus.
pub fn apparition_sur_la_neige(couches: Option<u8>, herbe_dessous: bool, lumiere: u8) -> bool {
    herbe_dessous && lumiere > 8 && couches_du_mod(couches)
}

/// La part du sol couvert de neige autour du joueur, en pour cent, sur `lues` colonnes lues.
pub fn part_couverte(neigeuses: usize, lues: usize) -> u8 {
    if lues == 0 {
        return 0;
    }
    ((neigeuses.min(lues) * 100 + lues / 2) / lues) as u8
}

// ---------------------------------------------------------------------------- feuilles mortes

/// La litière du jeu a 4 feuilles au plus.
pub const LITIERE_MAX: u8 = 4;
/// Part des colonnes sous le feuillage qui reçoivent des feuilles, en pour cent : un tapis troué,
/// pas une moquette.
pub const DENSITE_LITIERE: u64 = 70;
/// Une feuille se décompose en moyenne en tant de jours de jeu, en hiver et au printemps : une
/// litière pleine passe l'hiver (une saison de 28 jours) et s'efface au printemps.
pub const JOURS_PAR_FEUILLE: f32 = 7.0;

/// Au-delà de tant de jours d'écart entre la date du dernier passage d'une rangée et la date du jour,
/// le calendrier a sauté (`survie saison fixer`) : l'écart de dates compte comme du temps écoulé.
pub const SAUT_DE_CALENDRIER: i64 = 1;

/// Le temps écoulé depuis le dernier passage d'une rangée : les tics de jeu (`tics`, `None` à la
/// première visite), ou l'écart des dates du calendrier s'il dépasse `SAUT_DE_CALENDRIER` jours,
/// pour que la neige et la litière rattrapent un saut de date même quand le joueur est resté là
/// (retour de la session des visuels, 16/12/2026). Un calendrier remis en arrière compte aussi
/// comme un saut.
pub fn ecoule_rangee(tics: Option<i64>, jour_vu: Option<i64>, jour: i64) -> Option<i64> {
    let saut = jour_vu.map(|v| jour.saturating_sub(v).saturating_abs()).filter(|&d| d > SAUT_DE_CALENDRIER);
    match saut {
        Some(jours) => Some(jours.saturating_mul(crate::domaine::jour::TICS_PAR_JOUR).max(tics.unwrap_or(0))),
        None => tics,
    }
}

/// Le feuillage est-il celui d'un arbre à feuilles caduques qui fait de la litière ? Chêne, bouleau,
/// chêne noir, chêne pâle, et l'érable d'un autre mod s'il y en a un. Jamais les conifères, la jungle,
/// la mangrove, l'azalée, ni le cerisier et l'acacia (arbitrage C11). Le feuillage posé par un
/// joueur (`persistent=true`) est écarté par l'appelant (C8).
pub fn feuillage_caduc(nom: &str) -> bool {
    match nom {
        "minecraft:oak_leaves" | "minecraft:birch_leaves" | "minecraft:dark_oak_leaves" | "minecraft:pale_oak_leaves" => true,
        _ => nom.ends_with("_leaves") && nom.rsplit(':').next().is_some_and(|c| c.contains("maple")),
    }
}

/// Le sol porte-t-il des feuilles mortes ? L'herbe, la terre et le podzol ; jamais la terre labourée
/// (une culture), ni le chemin.
pub fn sol_de_litiere(nom: &str) -> bool {
    matches!(nom, "minecraft:grass_block" | "minecraft:dirt" | "minecraft:podzol")
}

/// La litière du jeu.
pub const LITIERE: &str = "minecraft:leaf_litter";

/// Ce qu'on traverse pour trouver le sol sous une branche : le bois et le feuillage d'un arbre
/// (jamais le bois écorcé, qui est d'un joueur), la liane, la mousse pendue au chêne pâle et la
/// neige posée sur une branche.
pub fn traverse_vers_le_sol(nom: &str) -> bool {
    bois_d_arbre(nom)
        || nom.ends_with("_leaves")
        || matches!(nom, "minecraft:vine" | "minecraft:pale_hanging_moss" | "minecraft:snow")
}

/// Le bois d'un arbre (bûche ou bois), jamais écorcé : le bois écorcé vient d'un joueur.
fn bois_d_arbre(nom: &str) -> bool {
    let court = nom.rsplit(':').next().unwrap_or(nom);
    !court.starts_with("stripped_") && (court.ends_with("_log") || court.ends_with("_wood"))
}

/// Le sol d'une colonne, lue de bas en haut jusque juste sous la hauteur que donne le jeu (`dessous` :
/// nom de chaque bloc et s'il est de l'air, le dernier juste sous cette hauteur). C'est l'indice du
/// plus haut bloc qui n'est ni de l'air, ni de la litière, ni du bois ou du feuillage d'arbre. Sous
/// une branche, la carte des hauteurs du jeu s'arrête au bois, au-dessus de la litière : sans cette
/// recherche, la litière de génération restait en hiver sous les branches (essai du 16/12/2026).
/// `None` : la colonne lue n'a que de l'air, de la litière et de l'arbre.
pub fn sol_sous_les_branches(dessous: &[(&str, bool)]) -> Option<usize> {
    dessous.iter().rposition(|&(nom, air)| !air && nom != LITIERE && !traverse_vers_le_sol(nom))
}

/// Un bloc au-dessus de la place d'une litière, de bas en haut : son nom, s'il est de l'air, et s'il
/// a été posé par un joueur (feuillage `persistent=true`).
#[derive(Clone, Copy, Debug)]
pub struct AuDessus<'a> {
    pub nom: &'a str,
    pub air: bool,
    pub persistant: bool,
}

/// La place est-elle sous un arbre à feuilles caduques ? Le premier bloc au-dessus est un feuillage
/// caduc de la nature (C8). Sous une branche, le premier bloc est du bois (ni écorcé, ni de joueur
/// reconnaissable) : la place compte si un feuillage caduc de la nature se trouve plus haut, avant
/// tout autre bloc (essai du 16/12/2026 : la litière de génération sous les branches).
pub fn sous_un_arbre_caduc(au_dessus: &[AuDessus<'_>]) -> bool {
    // Les lianes pendues aux branches se traversent, comme vers le sol (contre-revue passe 5,
    // SOL-m3).
    for b in au_dessus.iter().filter(|b| !b.air && b.nom != "minecraft:vine") {
        if feuillage_caduc(b.nom) {
            return !b.persistant;
        }
        if !bois_d_arbre(b.nom) {
            return false;
        }
    }
    false
}

/// Graine d'une colonne, la même à chaque passage : où tombent les feuilles, combien, dans quel sens.
pub fn graine_colonne(x: i32, z: i32) -> u64 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 29)
}

/// L'avancée de l'automne, de 0 (premier jour) à 1 (dernier) ; `None` hors de l'automne.
pub fn avancee_automne(date: &Date) -> Option<f32> {
    if date.saison != Saison::Automne || !date.position.is_finite() {
        return None;
    }
    Some(((date.position.rem_euclid(1.0) - 0.5) * 4.0).clamp(0.0, 1.0))
}

/// Les feuilles voulues sur une colonne sous un feuillage caduc : rien hors de l'automne ; en
/// automne, une feuille au début, quatre à la fin, à une près selon la colonne, et rien sur trois
/// colonnes sur dix.
pub fn litiere_voulue(date: &Date, graine: u64) -> u8 {
    let Some(a) = avancee_automne(date) else { return 0 };
    if graine % 100 >= DENSITE_LITIERE {
        return 0;
    }
    let base = 1 + (a * LITIERE_MAX as f32).floor() as i32;
    // Une colonne sur trois a une feuille de moins : le tapis n'est pas uniforme.
    let ecart = if (graine >> 8).is_multiple_of(3) { -1 } else { 0 };
    (base + ecart).clamp(1, LITIERE_MAX as i32) as u8
}

/// Ce que le passage du mod sait d'une litière.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Litiere {
    /// Feuilles en place (0 : aucune).
    pub actuelle: u8,
    /// Le mod l'a posée (marque du chunk) ; sinon, la génération du monde ou un joueur.
    pub du_mod: bool,
    /// En automne, les feuilles voulues sur la colonne (`litiere_voulue`, 0 hors d'un feuillage
    /// caduc) ; `None` hors de l'automne.
    pub voulue: Option<u8>,
    /// Un joueur l'a nettoyée : rien ne repousse avant l'automne suivant (arbitrage C9).
    pub nettoyee: bool,
    pub saison: Saison,
    /// Les feuilles du mod que la date permet encore (`litiere_permise`).
    pub permise: u8,
}

/// La litière d'une colonne est-elle au mod ? Celle qu'il a posée, et celle qu'il trouve en place au
/// premier passage sur la rangée (`rangee_adoptee` faux) : la litière de la génération du monde,
/// qui disparaît en hiver comme la sienne (décision de Kolann du 16/12/2026 : « disparaitre en
/// hivers »). Une litière posée par un joueur après ce premier passage n'est pas au mod.
pub fn litiere_adoptee(actuelle: u8, posee_par_le_mod: bool, rangee_adoptee: bool) -> bool {
    posee_par_le_mod || (actuelle > 0 && !rangee_adoptee)
}

/// Les feuilles du mod que la date permet : toutes en automne ; en hiver, de quatre au premier jour à
/// aucune à la mi-hiver ; aucune au printemps ni l'été. Kolann, 16/12/2026 : « La neige doit fondre
/// en été et les feuilles arriver a l'automne », « puis les feuille disparaissent en hivers ». Un
/// saut du calendrier vers le cœur de l'hiver les retire donc au passage suivant.
pub fn litiere_permise(date: &Date) -> u8 {
    match date.saison {
        Saison::Automne => LITIERE_MAX,
        Saison::Hiver => {
            let avancee = if date.position.is_finite() { ((date.position.rem_euclid(1.0) - 0.75) * 4.0).clamp(0.0, 1.0) } else { 1.0 };
            (LITIERE_MAX as f32 * (1.0 - 2.0 * avancee)).ceil().clamp(0.0, LITIERE_MAX as f32) as u8
        }
        Saison::Printemps | Saison::Ete => 0,
    }
}

/// Les feuilles après le passage du mod, `ecoule` tics après le précédent. Une litière que le mod
/// n'a pas posée (génération du monde, joueur) ne change jamais. En automne, les feuilles voulues
/// d'un coup, sans en retirer. En hiver et au printemps, la litière du mod se décompose au fil du
/// temps (`JOURS_PAR_FEUILLE`), jamais au-delà de ce que la date permet (`litiere_permise` : rien
/// après la mi-hiver) ; l'été, il n'en reste qu'après un saut du calendrier (`ecoule_rangee`).
pub fn litiere_apres(l: &Litiere, ecoule: i64, tirage: f32) -> u8 {
    let actuelle = l.actuelle.min(LITIERE_MAX);
    if actuelle > 0 && !l.du_mod {
        return actuelle;
    }
    match l.voulue {
        Some(_) if l.nettoyee => actuelle,
        Some(v) => v.min(LITIERE_MAX).max(actuelle),
        // L'été, il ne reste de la litière du mod qu'après un saut du calendrier : elle se décompose
        // de même.
        None if actuelle > 0 => {
            let feuilles = (ecoule.max(0) as f32 / (JOURS_PAR_FEUILLE * 24_000.0)).min(LITIERE_MAX as f32);
            let parties = feuilles.floor() + (tirage < feuilles - feuilles.floor()) as u8 as f32;
            actuelle.saturating_sub(parties.min(LITIERE_MAX as f32) as u8).min(l.permise)
        }
        None => actuelle,
    }
}

/// Le premier jour du prochain automne strictement après `jour` : une litière nettoyée par un joueur
/// ne repousse pas avant (arbitrage C9).
pub fn prochain_automne(jour: i64, jours_par_saison: u32) -> i64 {
    let jps = jours_par_saison.clamp(1, 10_000) as i64;
    let annee = 4 * jps;
    let debut = jour.div_euclid(annee).saturating_mul(annee).saturating_add(2 * jps);
    if debut > jour { debut } else { debut.saturating_add(annee) }
}

/// L'orientation de la litière d'une colonne (propriété `facing`).
pub fn orientation(graine: u64) -> &'static str {
    ["north", "east", "south", "west"][((graine >> 16) % 4) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::saisons::date;

    fn colonne(couches: u8, t_amb: f32, chute: Option<i64>) -> Colonne {
        Colonne { couches, t_amb, chute, soleil: 0.0, lumiere_bloc: 0, plafond: COUCHES_MAX }
    }

    #[test]
    fn l_herbe_reste_de_l_herbe_sous_la_neige_du_mod() {
        assert!(herbe_gardee_sous(Some(2), true));
        assert!(herbe_gardee_sous(Some(COUCHES_MAX), true));
        assert!(!herbe_gardee_sous(Some(1), true), "sous une couche, le jeu la garde lui-même");
        assert!(!herbe_gardee_sous(Some(COUCHES_MAX + 1), true), "neige épaisse : le jeu décide");
        assert!(!herbe_gardee_sous(Some(3), false), "sous un toit, ce n'est pas la neige du mod");
        assert!(!herbe_gardee_sous(None, true), "pas de neige : le jeu décide");
    }

    /// Un air : `ciel` dit s'il voit le ciel (seul le premier air d'une suite est demandé).
    fn air(ciel: bool) -> Option<(AuDessus<'static>, bool)> {
        Some((AuDessus { nom: "minecraft:air", air: true, persistant: false }, ciel))
    }

    fn plein(nom: &'static str) -> Option<(AuDessus<'static>, bool)> {
        Some((AuDessus { nom, air: false, persistant: false }, false))
    }

    fn feuille_de_joueur(nom: &'static str) -> Option<(AuDessus<'static>, bool)> {
        Some((AuDessus { nom, air: false, persistant: true }, false))
    }

    /// La montée sur une colonne écrite à la main, et les blocs dont la lumière du ciel a été lue.
    fn monter(colonne: &[Option<(AuDessus<'static>, bool)>]) -> (bool, Vec<usize>) {
        let mut lus = Vec::new();
        let oui = ciel_par_le_feuillage(colonne.iter().map(|b| b.map(|(b, _)| b)), |k| {
            lus.push(k);
            colonne[k].is_some_and(|(_, ciel)| ciel)
        });
        (oui, lus)
    }

    /// Défaut vu en jeu (mod 64bf489) : sous un chêne, la neige que le mod pose au sol (revue E2) voit
    /// une lumière du ciel sous 15, et l'herbe y devenait de la terre.
    #[test]
    fn sous_un_feuillage_l_herbe_est_gardee() {
        let chene = [air(false), air(false), plein("minecraft:oak_leaves"), plein("minecraft:oak_leaves"), air(true)];
        let (oui, lus) = monter(&chene);
        assert!(oui);
        assert_eq!(lus, [4], "la lumière n'est lue qu'au premier air au-dessus du feuillage");
        assert!(herbe_gardee_sous(Some(3), oui));
        let branche = [
            air(false),
            plein("minecraft:oak_log"),
            plein("minecraft:snow"),
            plein("minecraft:vine"),
            plein("minecraft:dark_oak_leaves"),
            plein("minecraft:dark_oak_wood"),
            air(false),
            air(false),
            plein("minecraft:dark_oak_leaves"),
            air(true),
            air(true),
        ];
        let (oui, lus) = monter(&branche);
        assert!(oui, "sous une branche, une liane, une neige sur la branche, une trouée dans la cime");
        assert_eq!(lus, [6, 9]);
        let chene_pale = [plein("minecraft:pale_hanging_moss"), plein("minecraft:pale_oak_leaves"), air(true)];
        assert!(monter(&chene_pale).0, "la mousse pendue au chêne pâle se traverse");
        let melange = [air(false), plein("minecraft:spruce_leaves"), plein("minecraft:birch_leaves"), air(true)];
        assert!(monter(&melange).0, "un feuillage d'une autre essence se traverse");
    }

    #[test]
    fn sous_un_toit_le_jeu_decide_comme_avant() {
        let toits = [
            [air(false), plein("minecraft:oak_planks"), air(true)],
            [air(false), plein("minecraft:stone_bricks"), plein("minecraft:oak_leaves")],
            [air(false), plein("minecraft:oak_leaves"), plein("minecraft:spruce_slab")],
        ];
        for toit in toits {
            assert!(!monter(&toit).0);
            assert!(!herbe_gardee_sous(Some(3), monter(&toit).0));
        }
        let haie = [air(false), feuille_de_joueur("minecraft:oak_leaves"), air(true)];
        assert!(!monter(&haie).0, "un toit de feuilles posées par un joueur est un toit");
        let sapin = [air(false), plein("minecraft:spruce_leaves"), air(true)];
        assert!(!monter(&sapin).0, "le mod ne neige pas au sol sous un conifère : neige d'un joueur");
        let charpente = [air(false), plein("minecraft:oak_log"), plein("minecraft:snow"), air(true)];
        assert!(!monter(&charpente).0, "des bûches sans feuillage : une charpente");
        let illisible = [air(false), None, air(true)];
        assert!(!monter(&illisible).0, "un bloc illisible : le jeu décide");
        let sous_terre = [air(false); HAUTEUR_VERS_LE_CIEL + 1];
        let (oui, lus) = monter(&sous_terre);
        assert!(!oui && lus.is_empty(), "une grotte : le ciel n'est jamais lu, ni trouvé");
        let mut haut = vec![plein("minecraft:oak_leaves"); HAUTEUR_VERS_LE_CIEL];
        haut.push(air(true));
        assert!(!monter(&haut).0, "au-delà de la hauteur lue, le jeu décide");
        let mut juste = vec![plein("minecraft:oak_leaves"); HAUTEUR_VERS_LE_CIEL - 1];
        juste.push(air(true));
        assert!(monter(&juste).0);
    }

    #[test]
    fn les_betes_naissent_sur_l_herbe_sous_la_neige_du_mod() {
        assert!(apparition_sur_la_neige(Some(3), true, 15));
        assert!(!apparition_sur_la_neige(Some(3), false, 15), "sur la pierre, non");
        assert!(!apparition_sur_la_neige(Some(3), true, 4), "dans le noir, non, comme dans le jeu");
        assert!(!apparition_sur_la_neige(Some(1), true, 15), "sous une couche, le jeu décide lui-même");
        assert!(!apparition_sur_la_neige(Some(6), true, 15));
    }

    #[test]
    fn la_neige_s_epaissit_avec_la_duree_de_la_chute_jusqu_au_plafond() {
        assert_eq!(couches_voulues(0, COUCHES_MAX), 1);
        assert_eq!(couches_voulues(TICS_PAR_COUCHE - 1, COUCHES_MAX), 1);
        assert_eq!(couches_voulues(TICS_PAR_COUCHE, COUCHES_MAX), 2);
        assert_eq!(couches_voulues(3 * TICS_PAR_COUCHE, COUCHES_MAX), 4);
        assert_eq!(couches_voulues(100 * TICS_PAR_COUCHE, COUCHES_MAX), COUCHES_MAX);
        assert_eq!(couches_voulues(100 * TICS_PAR_COUCHE, 9), COUCHES_MAX, "jamais au-delà du plafond du mod");
        assert_eq!(couches_voulues(-5, COUCHES_MAX), 1, "une horloge qui recule ne casse rien");
        // Une colonne revue après une absence prend d'un coup les couches de la chute (C2).
        assert_eq!(neige_apres(&colonne(0, -5.0, Some(10 * TICS_PAR_COUCHE)), 50_000, 0.5), 4);
        assert_eq!(neige_apres(&colonne(0, -5.0, Some(0)), 20, 0.5), 1);
        assert_eq!(neige_apres(&colonne(3, -5.0, Some(0)), 20, 0.5), 3, "une chute qui commence ne retire rien");
    }

    #[test]
    fn pres_d_une_cloture_la_neige_s_arrete_a_deux_couches() {
        let enclos = Colonne { plafond: COUCHES_PRES_D_UNE_CLOTURE, ..colonne(0, -5.0, Some(10 * TICS_PAR_COUCHE)) };
        assert_eq!(neige_apres(&enclos, 1_000, 0.5), 2);
        for nom in ["minecraft:oak_fence", "minecraft:cobblestone_wall", "minecraft:spruce_fence_gate", "minecraft:iron_door"] {
            assert!(fait_cloture(nom), "{nom}");
        }
        assert!(!fait_cloture("minecraft:oak_planks"));
        assert!(!fait_cloture("minecraft:oak_trapdoor"), "une trappe au sol ne fait pas clôture");
    }

    #[test]
    fn la_fonte_suit_les_degres_et_le_temps_ecoule() {
        // Quatre couches à +3 °C, à l'ombre : un jour de jeu.
        let jour = 24_000;
        assert_eq!(neige_apres(&colonne(4, 3.0, None), jour, 0.99), 0);
        assert_eq!(neige_apres(&colonne(4, 3.0, None), jour / 2, 0.99), 2);
        // La fonte ne dépend pas de la fréquence des visites : 24 passages d'une heure valent un jour.
        let mut c = colonne(4, 3.0, None);
        for i in 0..24 {
            c.couches = neige_apres(&c, 1_000, ((i * 7) % 24) as f32 / 24.0);
        }
        assert!(c.couches <= 1, "{}", c.couches);
        // Au soleil du zénith, deux fois plus vite ; près d'un feu, trois fois ; sous le soleil bas
        // d'hiver (force 0,35), un tiers plus vite (D2).
        assert_eq!(couches_fondues(3.0, 6_000, 1.0, 0, 0.99), 2);
        assert_eq!(couches_fondues(3.0, 12_000, 0.35, 0, 0.0), 3);
        assert_eq!(couches_fondues(3.0, 12_000, 0.35, 0, 0.99), 2);
        assert_eq!(couches_fondues(3.0, 12_000, 0.0, 0, 0.99), 2);
        assert_eq!(couches_fondues(3.0, 18_000, 0.35, 0, 0.99), 4);
        assert_eq!(couches_fondues(3.0, 18_000, 0.0, 0, 0.99), 3);
        assert_eq!(couches_fondues(3.0, 6_000, f32::NAN, 0, 0.99), 1);
        assert_eq!(couches_fondues(3.0, 6_000, 0.0, LUMIERE_TIEDE, 0.99), 3);
        assert_eq!(couches_fondues(3.0, 6_000, 0.0, 0, 0.99), 1);
        // Sous 0 °C ou entre 0 et 1 °C sans chute : rien, ou presque.
        assert_eq!(couches_fondues(-2.0, 100_000, 1.0, 0, 0.0), 0);
        assert_eq!(neige_apres(&colonne(3, 0.5, None), 1_200, 0.99), 3);
        assert_eq!(couches_fondues(f32::NAN, 1_000, 0.0, 0, 0.0), 0);
        assert_eq!(couches_fondues(3.0, -1_000, 0.0, 0, 0.0), 0, "une horloge qui recule ne fond rien");
        assert_eq!(couches_fondues(40.0, i64::MAX, 1.0, 15, 0.0), u8::MAX, "aucun débordement");
    }

    #[test]
    fn un_feu_proche_fait_fondre_la_neige_et_l_empeche_de_tomber() {
        let pres_du_feu = Colonne { lumiere_bloc: 15, ..colonne(4, -10.0, Some(10 * TICS_PAR_COUCHE)) };
        assert_eq!(neige_apres(&pres_du_feu, 20, 0.5), 0, "la règle du jeu : au-dessus de 11, elle fond toute");
        let lueur = Colonne { lumiere_bloc: 10, ..colonne(2, -10.0, Some(10 * TICS_PAR_COUCHE)) };
        assert_eq!(neige_apres(&lueur, 20, 0.5), 2, "à 10, elle ne s'épaissit plus mais ne fond pas");
        let sombre = Colonne { lumiere_bloc: 9, ..lueur };
        assert_eq!(neige_apres(&sombre, 20, 0.5), 4);
    }

    #[test]
    fn une_neige_plus_epaisse_que_le_plafond_n_est_pas_au_mod() {
        assert_eq!(neige_apres(&colonne(6, 20.0, None), 24_000, 0.0), 6);
        assert_eq!(neige_apres(&Colonne { lumiere_bloc: 15, ..colonne(8, 20.0, None) }, 20, 0.0), 8);
        assert_eq!(neige_apres(&colonne(3, f32::NAN, Some(0)), 20, 0.0), 3, "une température illisible ne change rien");
    }

    #[test]
    fn la_chute_se_compte_par_chunk_depuis_le_debut_du_froid() {
        // Il pleuvait depuis le tic 1 000 ; le chunk vu au tic 5 000 sans neige : elle a commencé après.
        assert_eq!(debut_de_chute(true, None, 1_000, Some(5_000)), Some(5_000));
        // Jamais vu : la neige tombe depuis le début de la précipitation.
        assert_eq!(debut_de_chute(true, None, 1_000, None), Some(1_000));
        // Vu avant la pluie : depuis le début de la pluie.
        assert_eq!(debut_de_chute(true, None, 1_000, Some(200)), Some(1_000));
        assert_eq!(debut_de_chute(true, Some(3_000), 1_000, Some(9_000)), Some(3_000), "la chute continue");
        assert_eq!(debut_de_chute(false, Some(3_000), 1_000, Some(9_000)), None, "le redoux l'arrête");
    }

    #[test]
    fn la_neige_se_pose_sur_ce_qui_la_porte() {
        assert!(porte_la_neige("minecraft:grass_block", true, None));
        assert!(porte_la_neige("minecraft:oak_leaves", true, None), "les feuilles la portent, comme dans le jeu");
        assert!(!porte_la_neige("minecraft:oak_fence", false, None));
        assert!(!porte_la_neige("minecraft:ice", true, None));
        assert!(!porte_la_neige("minecraft:packed_ice", true, None));
        assert!(porte_la_neige("minecraft:soul_sand", false, None));
        assert!(porte_la_neige("minecraft:snow", true, Some(8)));
        assert!(!porte_la_neige("minecraft:snow", false, Some(3)));
        // Ni le verre ni les vitres (C10).
        assert!(!porte_la_neige("minecraft:glass", true, None));
        assert!(!porte_la_neige("minecraft:white_stained_glass", true, None));
        assert!(!porte_la_neige("minecraft:tinted_glass", true, None));
        // Jamais une culture, ni un bloc du mod qui ne s'y prête pas.
        assert!(!porte_la_neige("minecraft:wheat", true, None));
        assert!(!porte_la_neige("realistic_survival:barley", true, None));
        assert!(!porte_la_neige("realistic_survival:shade_cloth", true, None));
        assert!(!porte_la_neige("realistic_survival:winter_fleece", true, None));
        assert!(!porte_la_neige("realistic_survival:mulch", true, None));
        assert!(!porte_la_neige("realistic_survival:fireplace", true, None));
        assert!(porte_la_neige("realistic_survival:rock_salt_ore", true, None));
        assert!(!porte_la_neige("realistic_survival:rock_salt_ore", false, None));
    }

    #[test]
    fn la_neige_remplace_l_herbe_courte_mais_pas_les_fleurs() {
        assert!(la_neige_remplace("minecraft:air"));
        assert!(la_neige_remplace("minecraft:short_grass"));
        assert!(la_neige_remplace("minecraft:fern"));
        for nom in ["minecraft:poppy", "minecraft:dandelion", "minecraft:tall_grass", "minecraft:oak_sapling", "minecraft:leaf_litter"] {
            assert!(!la_neige_remplace(nom), "{nom}");
        }
    }

    #[test]
    fn la_neige_du_jeu_ne_fond_que_sur_un_support_naturel() {
        for nom in ["minecraft:grass_block", "minecraft:podzol", "minecraft:stone", "minecraft:sand", "minecraft:spruce_leaves", "minecraft:snow_block", "minecraft:clay", "minecraft:mossy_cobblestone", "minecraft:spruce_log", "minecraft:andesite"] {
            assert!(support_naturel(nom), "{nom}");
        }
        for nom in ["minecraft:oak_planks", "minecraft:stone_bricks", "minecraft:smooth_stone_slab", "minecraft:stripped_oak_log", "minecraft:cobblestone"] {
            assert!(!support_naturel(nom), "{nom} : un décor posé reste");
        }
    }

    #[test]
    fn la_part_couverte_se_compte_en_pour_cent() {
        assert_eq!(part_couverte(0, 0), 0);
        assert_eq!(part_couverte(25, 25), 100);
        assert_eq!(part_couverte(12, 25), 48);
        assert_eq!(part_couverte(40, 25), 100, "jamais plus que tout");
    }

    #[test]
    fn les_feuilles_tombent_des_arbres_a_feuilles_caduques_seulement() {
        for f in ["oak", "birch", "dark_oak", "pale_oak"] {
            assert!(feuillage_caduc(&format!("minecraft:{f}_leaves")), "{f}");
        }
        assert!(feuillage_caduc("unmod:red_maple_leaves"), "l'érable d'un autre mod");
        for f in ["spruce", "jungle", "mangrove", "azalea", "flowering_azalea", "cherry", "acacia"] {
            assert!(!feuillage_caduc(&format!("minecraft:{f}_leaves")), "{f}");
        }
        assert!(!feuillage_caduc("minecraft:oak_log"));
        assert!(sol_de_litiere("minecraft:grass_block"));
        assert!(sol_de_litiere("minecraft:podzol"));
        assert!(!sol_de_litiere("minecraft:farmland"), "jamais dans une culture");
        assert!(!sol_de_litiere("minecraft:dirt_path"), "jamais sur un chemin");
        assert!(!sol_de_litiere("realistic_survival:mulch"));
    }

    const HERBE: (&str, bool) = ("minecraft:grass_block", false);
    const TERRE: (&str, bool) = ("minecraft:dirt", false);
    const VIDE: (&str, bool) = ("minecraft:air", true);
    const FEUILLE: (&str, bool) = (LITIERE, false);

    #[test]
    fn sans_branche_le_sol_est_juste_sous_la_hauteur_du_jeu() {
        assert_eq!(sol_sous_les_branches(&[TERRE, HERBE]), Some(1));
    }

    #[test]
    fn la_litiere_sous_un_tronc_se_trouve() {
        // Herbe, litière, deux d'air, puis une branche de chêne : la carte des hauteurs du jeu
        // s'arrête au-dessus du bois (relevé du 16/12/2026, litière sous `oak_log[axis=x]`).
        let colonne = [TERRE, HERBE, FEUILLE, VIDE, VIDE, ("minecraft:oak_log", false)];
        assert_eq!(sol_sous_les_branches(&colonne), Some(1));
    }

    #[test]
    fn la_litiere_sous_un_feuillage_epais_se_trouve() {
        // Du feuillage serré, puis plus haut une branche : le sol se trouve au travers des deux.
        let feuillage = ("minecraft:oak_leaves", false);
        let colonne = [HERBE, FEUILLE, feuillage, feuillage, feuillage, VIDE, ("minecraft:dark_oak_wood", false), ("minecraft:vine", false)];
        assert_eq!(sol_sous_les_branches(&colonne), Some(0));
        // Une neige posée sur la branche ne l'arrête pas non plus.
        let enneigee = [HERBE, VIDE, ("minecraft:birch_log", false), ("minecraft:snow", false)];
        assert_eq!(sol_sous_les_branches(&enneigee), Some(0));
    }

    fn dessus(nom: &str) -> AuDessus<'_> {
        AuDessus { nom, air: nom == "minecraft:air", persistant: false }
    }

    #[test]
    fn sous_une_branche_de_chene_la_litiere_est_voulue() {
        let air = dessus("minecraft:air");
        assert!(sous_un_arbre_caduc(&[air, dessus("minecraft:oak_leaves")]));
        assert!(sous_un_arbre_caduc(&[air, dessus("minecraft:oak_log"), air, dessus("minecraft:oak_leaves")]));
        // Sous une branche sans feuillage au-dessus, ou sous un sapin : rien.
        assert!(!sous_un_arbre_caduc(&[air, dessus("minecraft:oak_log"), air]));
        // Contre-revue passe 5, SOL-m3 : des lianes sous la cime du chêne n'arrêtent pas la recherche.
        assert!(sous_un_arbre_caduc(&[air, dessus("minecraft:vine"), dessus("minecraft:oak_leaves")]));
        assert!(!sous_un_arbre_caduc(&[dessus("minecraft:spruce_log"), dessus("minecraft:spruce_leaves")]));
        // Une poutre écorcée, des planches ou un feuillage de joueur : rien (C8).
        assert!(!sous_un_arbre_caduc(&[dessus("minecraft:stripped_oak_log"), dessus("minecraft:oak_leaves")]));
        assert!(!sous_un_arbre_caduc(&[dessus("minecraft:oak_planks"), dessus("minecraft:oak_leaves")]));
        let pose = AuDessus { persistant: true, ..dessus("minecraft:oak_leaves") };
        assert!(!sous_un_arbre_caduc(&[air, dessus("minecraft:oak_log"), pose]));
    }

    #[test]
    fn un_ouvrage_de_joueur_arrete_la_recherche() {
        // Une poutre écorcée ou des planches : c'est le sol lu, la litière dessous n'est pas du mod.
        assert_eq!(sol_sous_les_branches(&[HERBE, FEUILLE, ("minecraft:stripped_oak_log", false)]), Some(2));
        assert_eq!(sol_sous_les_branches(&[HERBE, FEUILLE, VIDE, ("minecraft:oak_planks", false)]), Some(3));
        assert_eq!(sol_sous_les_branches(&[VIDE, ("minecraft:oak_leaves", false)]), None);
    }

    /// Le jour `j` d'une année de 28 jours par saison (automne : jours 56 à 83).
    fn jour(j: i64) -> Date {
        date(j, 0.5, 28)
    }

    #[test]
    fn la_litiere_s_epaissit_au_fil_de_l_automne() {
        assert_eq!(avancee_automne(&jour(30)), None, "l'été n'en pose pas");
        assert_eq!(avancee_automne(&jour(90)), None, "l'hiver non plus");
        // Une colonne dense, sans feuille de moins (graine choisie).
        let g = (0..1000u64).find(|g| g % 100 < DENSITE_LITIERE && (g >> 8) % 3 != 0).unwrap();
        let au_fil: Vec<u8> = [56, 63, 70, 77, 83].iter().map(|j| litiere_voulue(&jour(*j), g)).collect();
        assert_eq!(au_fil, [1, 2, 3, 4, 4]);
        assert_eq!(litiere_voulue(&jour(30), g), 0);
        // Trois colonnes sur dix restent nues, quelle que soit l'avancée.
        let nue = (0..1000u64).find(|g| g % 100 >= DENSITE_LITIERE).unwrap();
        assert_eq!(litiere_voulue(&jour(83), nue), 0);
        // Sur un grand nombre de colonnes, la densité est tenue.
        let pleines = (0..10_000).filter(|i| litiere_voulue(&jour(80), graine_colonne(*i, i * 7)) > 0).count();
        assert!((6_000..8_000).contains(&pleines), "{pleines}");
    }

    fn litiere(actuelle: u8, voulue: Option<u8>, saison: Saison) -> Litiere {
        Litiere { actuelle, du_mod: true, voulue, nettoyee: false, saison, permise: LITIERE_MAX }
    }

    #[test]
    fn la_litiere_prend_d_un_coup_les_feuilles_voulues_en_automne() {
        assert_eq!(litiere_apres(&litiere(0, Some(3), Saison::Automne), 20, 0.0), 3, "rattrapage en une passe (C2)");
        assert_eq!(litiere_apres(&litiere(3, Some(1), Saison::Automne), 20, 0.0), 3, "en automne, rien ne part");
        assert_eq!(litiere_apres(&litiere(3, Some(0), Saison::Automne), 20, 0.0), 3, "ni sous un conifère");
        assert_eq!(litiere_apres(&litiere(9, Some(9), Saison::Automne), 20, 0.0), LITIERE_MAX, "une valeur hors bornes est ramenée");
        let nettoyee = Litiere { nettoyee: true, ..litiere(0, Some(4), Saison::Automne) };
        assert_eq!(litiere_apres(&nettoyee, 20, 0.0), 0, "nettoyée par un joueur : pas avant l'automne suivant (C9)");
    }

    #[test]
    fn seule_la_litiere_du_mod_se_decompose_en_hiver_et_au_printemps() {
        let semaine = (JOURS_PAR_FEUILLE * 24_000.0) as i64;
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Hiver), semaine, 0.99), 3);
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Printemps), 2 * semaine, 0.99), 2);
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Hiver), semaine / 2, 0.2), 3, "une demi-feuille part une fois sur deux");
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Hiver), semaine / 2, 0.8), 4);
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Ete), 10 * semaine, 0.0), 0, "l'été, ce qui reste après un saut de date part");
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Hiver), -semaine, 0.0), 4, "une horloge qui recule ne retire rien");
        // La litière de la génération du monde, ou d'un joueur, ne change jamais.
        let du_monde = Litiere { du_mod: false, ..litiere(3, None, Saison::Hiver) };
        assert_eq!(litiere_apres(&du_monde, 100 * semaine, 0.0), 3);
        let du_monde_en_automne = Litiere { du_mod: false, ..litiere(1, Some(4), Saison::Automne) };
        assert_eq!(litiere_apres(&du_monde_en_automne, 20, 0.0), 1, "le mod ne l'épaissit pas non plus");
    }

    #[test]
    fn la_litiere_de_generation_est_adoptee_au_premier_passage() {
        assert!(litiere_adoptee(3, false, false), "génération, premier passage : adoptée");
        assert!(!litiere_adoptee(3, false, true), "posée par un joueur après le premier passage : à lui");
        assert!(litiere_adoptee(2, true, true), "posée par le mod");
        assert!(!litiere_adoptee(0, false, false), "rien en place : rien à adopter");
        // Adoptée, elle part à la mi-hiver comme celle du mod.
        let l = Litiere {
            du_mod: litiere_adoptee(4, false, false),
            permise: litiere_permise(&date(99, 0.0, 28)),
            ..litiere(4, None, Saison::Hiver)
        };
        assert_eq!(litiere_apres(&l, 0, 0.9), 0);
    }

    #[test]
    fn la_litiere_du_mod_a_disparu_avant_le_coeur_de_l_hiver() {
        // 28 jours par saison : automne aux jours 56 à 83, hiver aux jours 84 à 111.
        assert_eq!(litiere_permise(&date(70, 0.5, 28)), LITIERE_MAX);
        assert_eq!(litiere_permise(&date(84, 0.0, 28)), LITIERE_MAX, "premier jour de l'hiver");
        assert!(litiere_permise(&date(91, 0.0, 28)) < LITIERE_MAX);
        assert_eq!(litiere_permise(&date(98, 0.0, 28)), 0, "mi-hiver");
        assert_eq!(litiere_permise(&date(110, 0.0, 28)), 0);
        assert_eq!(litiere_permise(&date(120, 0.0, 28)), 0, "printemps");
        assert_eq!(litiere_permise(&date(140, 0.0, 28)), 0, "été");
        // Juste après un saut de l'automne au cœur de l'hiver (jour 100), même sans temps écoulé.
        let l = Litiere { permise: litiere_permise(&date(99, 0.0, 28)), ..litiere(4, None, Saison::Hiver) };
        assert_eq!(litiere_apres(&l, 0, 0.9), 0);
        // La litière de génération reste (C7).
        let du_monde = Litiere { du_mod: false, permise: 0, ..litiere(3, None, Saison::Hiver) };
        assert_eq!(litiere_apres(&du_monde, 0, 0.9), 3);
    }

    #[test]
    fn un_saut_du_calendrier_compte_comme_du_temps_ecoule() {
        let jour = crate::domaine::jour::TICS_PAR_JOUR;
        assert_eq!(ecoule_rangee(Some(300), Some(70), 70), Some(300), "même jour : les tics");
        assert_eq!(ecoule_rangee(Some(300), Some(70), 71), Some(300), "un jour d'écart : les tics");
        assert_eq!(ecoule_rangee(Some(300), Some(78), 100), Some(22 * jour), "saut de l'automne à l'hiver");
        assert_eq!(ecoule_rangee(Some(300), Some(100), 78), Some(22 * jour), "calendrier remis en arrière");
        assert_eq!(ecoule_rangee(None, None, 100), None, "première visite");
        assert_eq!(ecoule_rangee(Some(30 * jour), Some(78), 81), Some(30 * jour), "le plus long des deux");
        assert!(ecoule_rangee(Some(0), Some(i64::MIN + 1), i64::MAX).is_some(), "aucun débordement");
        // La litière d'automne du mod, après un saut à l'hiver puis à l'été : elle part.
        let ecoule = ecoule_rangee(Some(300), Some(78), 100).unwrap_or(0);
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Hiver), ecoule, 0.5), 1);
        let ecoule = ecoule_rangee(Some(300), Some(78), 130).unwrap_or(0);
        assert_eq!(litiere_apres(&litiere(4, None, Saison::Ete), ecoule, 0.5), 0);
    }

    #[test]
    fn le_prochain_automne_vient_apres_le_jour_donne() {
        // 28 jours par saison : l'automne commence aux jours 56, 168, 280…
        assert_eq!(prochain_automne(10, 28), 56);
        assert_eq!(prochain_automne(56, 28), 168, "nettoyée le premier jour de l'automne : l'an prochain");
        assert_eq!(prochain_automne(70, 28), 168);
        assert_eq!(prochain_automne(100, 28), 168);
        assert_eq!(prochain_automne(-5, 28), 56, "un jour négatif ne casse rien");
        assert!(prochain_automne(i64::MAX - 3, 28) >= i64::MAX - 3, "aucun débordement");
    }

    #[test]
    fn la_graine_d_une_colonne_ne_change_pas_et_les_orientations_varient() {
        assert_eq!(graine_colonne(12, -40), graine_colonne(12, -40));
        assert_ne!(graine_colonne(12, -40), graine_colonne(-40, 12));
        let sens: std::collections::HashSet<&str> = (0..64).map(|i| orientation(graine_colonne(i, 3))).collect();
        assert_eq!(sens.len(), 4);
    }
}
