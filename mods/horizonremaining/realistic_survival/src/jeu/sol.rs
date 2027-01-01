//! Le sol des saisons (lot « sol ») : la neige et les feuilles mortes, posées et retirées par le
//! mod autour des joueurs. Les règles sont dans `domaine::sol` ; ce module lit le monde et applique.
//!
//! **Balayage borné** : à chaque tic de l'Overworld, `RANGEES_MAX` rangées de 16 colonnes au plus
//! (48 colonnes), prises dans les 7 × 7 chunks autour des joueurs, les plus proches d'abord. Chaque
//! joueur en a `max(1, RANGEES_MAX / n)`, et le premier servi tourne d'un tic à l'autre ; une rangée
//! vue par un joueur ne l'est pas par un autre au même moment (arbitrage C5). Une rangée n'est
//! traitée que si son chunk et ses quatre voisins sont chargés (S6). Une lecture du monde par passe
//! (`read_columns`), quelques écritures (`set_block`, comme la glace qui gèle, `jeu::glace`). Aucune
//! file.
//!
//! **Le temps écoulé** : chaque chunk garde (pièce jointe `etat::SOL`, de taille fixe) le tic du
//! dernier passage de chaque rangée ; la neige fond et la litière se décompose du temps écoulé depuis
//! (C2, C5). Un joueur qui revient trouve d'un coup l'état voulu pour la date et le climat, rangée
//! après rangée, en une dizaine de secondes autour de lui.
//!
//! **Ce que le mod touche** (C7) : le chunk garde aussi les colonnes où le mod a posé de la neige ou
//! de la litière. Le mod pose sur l'air, l'herbe courte, la fougère, ou une litière à lui ; il ne
//! retire que ce qu'il a posé, et la neige naturelle du jeu sur un support naturel. La litière de la
//! génération du monde ou d'un joueur reste. Module « neige » coupé, la neige du mod fond sans être
//! remplacée (C12).
//!
//! **Si l'on retire le mod** : la neige et la litière posées restent telles quelles (le jeu ne les
//! fait fondre que près d'une lumière forte) ; l'herbe sous deux couches de neige ou plus redevient
//! de la terre à son tic aléatoire, comme sous une neige posée à la main.
//!
//! Le temps passé est mesuré à chaque tic et dans les deux crochets, et se lit par `/survie sol`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use mod_api::{
    BlockFace, BlockState, ColumnBlocks, Heightmap, Holder, ItemStack, LevelDimension, LevelHost, LevelRef,
    LightLayer, PlayerRef, ServerHost, SupportType, Text,
};

use crate::domaine::climat;
use crate::domaine::meteo::Hasard;
use crate::domaine::saisons::Saison;
use crate::domaine::sol::{self, Colonne, Litiere};
use crate::jeu::bouilloire::poser;
use crate::jeu::eau::message;
use crate::jeu::etat::{self, JAMAIS, SOL, SolDuChunk, verrou};
use crate::jeu::lecture::{self, InfoBloc, OVERWORLD};
use crate::jeu::serveur::{self, Moment};

/// Chunks balayés autour d'un joueur : 3 de chaque côté (48 blocs, ce qu'il voit de près).
const RAYON_CHUNKS: i32 = 3;
/// Rangées de 16 colonnes au plus par tic, tous joueurs compris (48 colonnes).
const RANGEES_MAX: usize = 3;
/// Rangées regardées au plus par joueur et par tic pour en trouver à traiter (déjà vues, non chargées).
const ESSAIS_PAR_JOUEUR: usize = 32;
/// Une rangée revue il y a moins de tant de tics est laissée : un autre joueur vient d'y passer.
const REVUE_MIN: i64 = 200;
/// Climats de colonne calculés au plus par tic quand le cache n'en a pas (cinq lectures de biome
/// chacun).
const CLIMATS_PAR_TIC: usize = 4;
/// Hauteur sous le feuillage où l'on cherche les feuilles au-dessus du sol, en blocs.
const HAUTEUR_FEUILLAGE: u32 = 12;
/// Blocs lus sous la hauteur que donne le jeu, pour trouver la litière sous une branche
/// (`sol::sol_sous_les_branches`) : la hauteur du feuillage et le bloc du sol.
const SOUS_LES_BRANCHES: u32 = HAUTEUR_FEUILLAGE + 1;
/// Pas de la grille de 5 × 5 colonnes qui compte la neige autour du joueur (± 6 blocs).
const PAS_COUVERTURE: i32 = 3;
/// Une neige posée à moins de tant de blocs d'un joueur lui vaut le conseil de la neige (E7).
const RAYON_CONSEIL: i32 = 24;
/// Une pièce suivie sous un toit plus chaude que ceci (°C) garde son toit sans neige (C10).
const PIECE_CHAUFFEE: f32 = 0.0;

const NEIGE: &str = "minecraft:snow";
const LITIERE: &str = sol::LITIERE;
const AIR: &str = "minecraft:air";
const HERBE: &str = "minecraft:grass_block";

/// Les bêtes d'herbage que le jeu ne fait naître que sur l'herbe.
const BETES_D_HERBAGE: [&str; 6] =
    ["minecraft:cow", "minecraft:sheep", "minecraft:pig", "minecraft:chicken", "minecraft:horse", "minecraft:donkey"];

/// Les 7 × 7 chunks autour d'un joueur, du plus proche au plus loin : un joueur qui arrive voit
/// d'abord le sol à ses pieds prendre son état.
static ORDRE: LazyLock<Vec<(i32, i32)>> = LazyLock::new(|| {
    let mut v: Vec<(i32, i32)> = (-RAYON_CHUNKS..=RAYON_CHUNKS)
        .flat_map(|dx| (-RAYON_CHUNKS..=RAYON_CHUNKS).map(move |dz| (dx, dz)))
        .collect();
    v.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dx, dz));
    v
});

/// Les rangées que chaque joueur reçoit à chaque tic : `max(1, RANGEES_MAX / n)` (arbitrage C5).
fn rangees_par_joueur(joueurs: usize) -> usize {
    (RANGEES_MAX / joueurs.max(1)).max(1)
}

// ---------------------------------------------------------------- mesures

/// Ce que le sol a fait et coûté depuis le démarrage du serveur : des compteurs atomiques, lus et
/// écrits sans verrou, du tic comme des crochets (revue S5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum M {
    Tics,
    Nanos,
    PireNanos,
    Lents,
    TresLents,
    Rangees,
    CouchesPosees,
    CouchesFondues,
    FeuillesPosees,
    FeuillesRetirees,
    NeigeDuJeu,
    NeigeDuJeuRefusee,
    GlaceDuJeuRefusee,
    HerbeGardee,
    HerbeGardeeSousFeuillage,
    HerbeLaissee,
    FormeAppels,
    FormeNanos,
    HerbeAppels,
    HerbeNanos,
    PireHerbeNanos,
}

const NOMBRE_DE_MESURES: usize = M::PireHerbeNanos as usize + 1;
static MESURES: [AtomicU64; NOMBRE_DE_MESURES] = [const { AtomicU64::new(0) }; NOMBRE_DE_MESURES];

fn ajouter(m: M, v: u64) {
    MESURES[m as usize].fetch_add(v, Ordering::Relaxed);
}

fn mesure(m: M) -> u64 {
    MESURES[m as usize].load(Ordering::Relaxed)
}

fn nanos_depuis(debut: Instant) -> u64 {
    debut.elapsed().as_nanos().min(u64::MAX as u128) as u64
}

// ---------------------------------------------------------------- état en mémoire

/// Ce que le serveur sait de l'air d'un joueur, relevé chaque seconde (`noter_ici`).
#[derive(Clone, Copy, Debug)]
struct Ici {
    t_amb: f32,
    precipitation: bool,
}

#[derive(Default)]
struct Etat {
    /// Début de la précipitation en cours sur l'Overworld (tic du jeu).
    debut_pluie: Option<i64>,
    /// Part du sol couvert de neige autour de chaque joueur connecté, en pour cent.
    couvertures: HashMap<u128, u8>,
    /// Le biome a-t-il des précipitations (le désert n'en a pas) ?
    precipitations: HashMap<String, bool>,
    /// Où en est le balayage de chaque joueur dans ses 7 × 7 chunks.
    curseurs: HashMap<u128, usize>,
    /// L'air de chaque joueur connecté.
    ici: HashMap<u128, Ici>,
    /// Les joueurs dont on sait qu'ils ont eu le conseil de la neige (sans relire leur état).
    conseilles: HashSet<u128>,
    /// Dernier essai de conseil de la neige, par joueur (tic du jeu) : un message refusé se
    /// retente au plus une fois par seconde.
    essais_de_conseil: HashMap<u128, i64>,
}

/// Tics entre deux essais du conseil de la neige pour un même joueur.
const ESSAI_DE_CONSEIL: i64 = 20;

static ETAT: LazyLock<Mutex<Etat>> = LazyLock::new(|| Mutex::new(Etat::default()));

fn etat_sol() -> std::sync::MutexGuard<'static, Etat> {
    verrou(&ETAT)
}

/// Marque la rangée `rz` dans un masque de rangées.
fn marquer_rangee(masque: &mut u16, rz: usize) {
    if rz < 16 {
        *masque |= 1 << rz;
    }
}

/// Le temps écoulé depuis le dernier passage de la rangée `rz`, saut du calendrier compris
/// (`sol::ecoule_rangee`) ; `None` à la première visite.
fn ecoule(ctx: &Contexte, c: &SolDuChunk, rz: usize) -> Option<i64> {
    let tics = date(c.vu[rz]).map(|v| ctx.game_time.saturating_sub(v));
    sol::ecoule_rangee(tics, date(c.jour_vu[rz]), ctx.moment.date.jour)
}

/// Le tic d'un champ `SolDuChunk`, `None` pour `JAMAIS`.
fn date(t: i64) -> Option<i64> {
    (t != JAMAIS).then_some(t)
}

/// Le bit de la colonne `x` (locale) dans le masque d'une rangée.
fn bit(masque: u16, x: usize) -> bool {
    masque >> x & 1 == 1
}

fn marquer(masque: &mut u16, x: usize, oui: bool) {
    if oui {
        *masque |= 1 << x;
    } else {
        *masque &= !(1 << x);
    }
}

// ---------------------------------------------------------------- le tic

/// Une rangée à traiter : le chunk et la rangée (z local).
type Rangee = ([i32; 2], usize);

/// Ce qu'un tic sait une fois pour toutes (revue S4).
struct Contexte {
    dimension: String,
    moment: Moment,
    game_time: i64,
    pluie: bool,
    debut_pluie: i64,
    neige: bool,
    feuilles: bool,
}

/// Le tic de l'Overworld : choisit les rangées autour des joueurs, y passe la neige puis les
/// feuilles, compte la neige autour des joueurs dont c'est la seconde. Mesure ce qu'il coûte.
pub fn tic(host: &mut dyn ServerHost, ici: LevelRef, game_time: i64) {
    let Some(dimension) = ici.dimension().id(host).map(|d| d.to_string()) else { return };
    // La neige et les arbres de saison sont ceux du ciel de l'Overworld.
    if dimension != OVERWORLD {
        return;
    }
    // Le début de la précipitation se suit même sans joueur (arbitrage C4).
    let pluie = ici.is_raining(host).unwrap_or(false);
    let debut_pluie = {
        let mut e = etat_sol();
        if pluie {
            *e.debut_pluie.get_or_insert(game_time)
        } else {
            e.debut_pluie = None;
            game_time
        }
    };
    let mut joueurs = ici.online_players(host).unwrap_or_default();
    // Un joueur dans ses premières secondes ne fait rien poser autour de lui : sa connexion reçoit
    // ses chunks (voir `serveur::ATTENTE_D_ARRIVEE`).
    joueurs.retain(|j| !serveur::en_arrivee(j.uuid()));
    if joueurs.is_empty() {
        return;
    }
    let debut = Instant::now();
    let moment = serveur::moment();
    let r = &moment.reglages;
    // Module « neige » coupé, le balayage continue : la neige du mod fond sans être remplacée (C12).
    // Saisons coupées, la date ne bouge plus : pas de feuilles (F10).
    let (neige, feuilles) = (r.modules.neige, r.modules.feuilles && r.modules.saisons);
    let ctx = Contexte { dimension, moment, game_time, pluie, debut_pluie, neige, feuilles };

    let mut chunks: HashMap<[i32; 2], SolDuChunk> = HashMap::new();
    let rangees = choisir(host, ici, &joueurs, game_time, &mut chunks);
    let mut posees = Vec::new();
    if !rangees.is_empty() {
        let mut hasard = Hasard::new((game_time as u64).wrapping_mul(0x9E37_79B9) ^ 0x5D0_1E5);
        passer_la_neige(host, ici, &ctx, &rangees, &mut chunks, &mut hasard, &mut posees);
        if ctx.feuilles {
            passer_les_feuilles(host, ici, &ctx, &rangees, &mut chunks, &mut hasard);
        }
        for &(chunk, rz) in &rangees {
            if let Some(c) = chunks.get_mut(&chunk) {
                c.vu[rz] = game_time;
                c.jour_vu[rz] = ctx.moment.date.jour;
            }
        }
        for (chunk, c) in chunks {
            serveur::ecrire(host, &SOL, Holder::Chunk(chunk), c);
        }
    }
    if !posees.is_empty() {
        conseiller(host, ici, &joueurs, &posees, game_time);
    }
    // La neige autour de chaque joueur, une fois par seconde, décalée d'un joueur à l'autre.
    for j in &joueurs {
        let uuid = j.uuid();
        if (game_time + (uuid % 20) as i64) % 20 != 0 {
            continue;
        }
        let Some(p) = j.entity().position(host) else { continue };
        let centre = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
        let part = if neige { couverture(host, ici, &ctx.dimension, centre) } else { 0 };
        etat_sol().couvertures.insert(uuid, part);
    }
    let nanos = nanos_depuis(debut);
    ajouter(M::Tics, 1);
    ajouter(M::Nanos, nanos);
    MESURES[M::PireNanos as usize].fetch_max(nanos, Ordering::Relaxed);
    ajouter(M::Lents, (nanos > 1_000_000) as u64);
    ajouter(M::TresLents, (nanos > 5_000_000) as u64);
    ajouter(M::Rangees, rangees.len() as u64);
}

/// Les rangées de ce tic : chaque joueur, en commençant par un autre à chaque tic, avance dans ses
/// 7 × 7 chunks du plus proche au plus loin ; une rangée déjà prise, vue il y a peu, ou dont le
/// chunk ou un voisin n'est pas chargé est passée. Les chunks lus sont gardés dans `chunks`.
fn choisir(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    joueurs: &[PlayerRef],
    game_time: i64,
    chunks: &mut HashMap<[i32; 2], SolDuChunk>,
) -> Vec<Rangee> {
    let n = joueurs.len();
    let par_joueur = rangees_par_joueur(n);
    let depart = game_time.rem_euclid(n.max(1) as i64) as usize;
    let tour = ORDRE.len() * 16;
    let mut prises: Vec<Rangee> = Vec::with_capacity(RANGEES_MAX);
    let mut vues: HashSet<Rangee> = HashSet::new();
    let mut charges: HashMap<[i32; 2], bool> = HashMap::new();
    for k in 0..n {
        if prises.len() >= RANGEES_MAX {
            break;
        }
        let j = joueurs[(depart + k) % n];
        let Some(p) = j.entity().position(host) else { continue };
        let (cx, cz) = ((p[0].floor() as i32) >> 4, (p[2].floor() as i32) >> 4);
        let mut curseur = etat_sol().curseurs.get(&j.uuid()).copied().unwrap_or(0) % tour;
        let mut siennes = 0;
        for _ in 0..ESSAIS_PAR_JOUEUR {
            if siennes >= par_joueur || prises.len() >= RANGEES_MAX {
                break;
            }
            let (dx, dz) = ORDRE[curseur / 16];
            let rangee = ([cx + dx, cz + dz], curseur % 16);
            curseur = (curseur + 1) % tour;
            if !vues.insert(rangee) || !voisins_charges(host, ici, rangee.0, &mut charges) {
                continue;
            }
            // Un chunk dont la pièce jointe ne se lit pas est laissé : l'écrire effacerait ses marques.
            let c = match chunks.entry(rangee.0) {
                std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                std::collections::hash_map::Entry::Vacant(v) => {
                    let Some(lu) = serveur::lire(host, &SOL, Holder::Chunk(rangee.0)) else { continue };
                    v.insert(lu)
                }
            };
            // Une horloge remise en arrière ne gèle pas la rangée (contre-revue passe 5, SOL-m1).
            if date(c.vu[rangee.1]).is_some_and(|v| revue_recente(game_time, v)) {
                continue;
            }
            prises.push(rangee);
            siennes += 1;
        }
        etat_sol().curseurs.insert(j.uuid(), curseur);
    }
    // Les chunks lus pour rien (rangées revues il y a peu) ne sont pas réécrits.
    chunks.retain(|c, _| prises.iter().any(|(p, _)| p == c));
    prises
}

/// Le chunk et ses quatre voisins sont-ils chargés (revue S6) ? Une colonne au bord des chunks
/// chargés lirait des voisins vides.
fn voisins_charges(host: &dyn mod_api::Host, ici: LevelRef, chunk: [i32; 2], vus: &mut HashMap<[i32; 2], bool>) -> bool {
    [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]].iter().all(|d| {
        let c = [chunk[0] + d[0], chunk[1] + d[1]];
        *vus.entry(c).or_insert_with(|| ici.is_loaded(host, [c[0] * 16 + 8, 64, c[1] * 16 + 8]))
    })
}

/// Les colonnes de ces rangées, dans l'ordre : 16 par rangée.
fn colonnes(rangees: &[Rangee]) -> Vec<(i32, i32)> {
    rangees
        .iter()
        .flat_map(|&(c, rz)| (0..16).map(move |x| (c[0] * 16 + x, c[1] * 16 + rz as i32)))
        .collect()
}

/// Le bloc `k` (0 en bas) de la colonne `i` d'une lecture de `par_colonne` blocs par colonne.
fn bloc(lu: &ColumnBlocks, i: usize, par_colonne: usize, k: usize) -> Option<BlockState> {
    let index = *lu.blocks.get(i.checked_mul(par_colonne)?.checked_add(k)?)?;
    lu.palette.get(index as usize).copied()
}

/// La température de l'air en `pos`, et s'il y tombe quelque chose (le désert n'a pas de
/// précipitation). `None` : le climat de la colonne n'est pas connu et le budget du tic est épuisé,
/// ou il n'a pu être lu en entier (un climat incomplet n'est pas gardé, S11).
fn air_au(host: &mut dyn ServerHost, ici: LevelRef, ctx: &Contexte, pos: [i32; 3], climats: &mut usize) -> Option<(f32, bool)> {
    let climat = match lecture::climat_retenu(&ctx.dimension, pos) {
        Some(c) => c,
        None if *climats < CLIMATS_PAR_TIC => {
            *climats += 1;
            let c = lecture::climat_complet(host, ici, pos)?;
            lecture::retenir_climat(&ctx.dimension, pos, &c);
            c
        }
        None => return None,
    };
    // La pluie du jeu sur la colonne ; la règle du mod décide de ce qui tombe (`meteo::pleut_ici` :
    // sous les tropiques, l'averse de l'heure), la même pour l'air et pour la neige (revue C).
    let pluie_du_jeu = ctx.pluie && precipite(host, ici, &climat.biome);
    let (t, env) = lecture::temperature_au(&ctx.moment, &ctx.dimension, pos, 15, pluie_du_jeu)?;
    Some((t, env.precipitation))
}

/// Le biome a-t-il des précipitations ? Gardé par biome (une centaine dans le jeu).
fn precipite(host: &dyn mod_api::Host, ici: LevelRef, biome: &str) -> bool {
    if let Some(&p) = etat_sol().precipitations.get(biome) {
        return p;
    }
    let p = ici.biome_properties(host, biome).map(|b| b.has_precipitation).unwrap_or(true);
    let mut e = etat_sol();
    if e.precipitations.len() > 1024 {
        e.precipitations.clear();
    }
    e.precipitations.insert(biome.to_string(), p);
    p
}

/// Une clôture, un mur, un portillon ou une porte parmi les 8 voisines de `pos`, au niveau de la
/// neige (C3) ?
fn pres_d_une_cloture(host: &dyn mod_api::Host, ici: LevelRef, pos: [i32; 3]) -> bool {
    (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))).filter(|&d| d != (0, 0)).any(|(dx, dz)| {
        lecture::bloc_a(host, ici, [pos[0] + dx, pos[1], pos[2] + dz]).is_some_and(|b| sol::fait_cloture(&b.nom))
    })
}

/// La neige : lue du dessus (`MotionBlocking` : sur le sol nu, les feuilles ou un toit), deux blocs
/// sous la hauteur de la colonne et un au-dessus. Une neige de deux couches et plus arrête le
/// mouvement : elle est alors sous la hauteur.
fn passer_la_neige(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    ctx: &Contexte,
    rangees: &[Rangee],
    chunks: &mut HashMap<[i32; 2], SolDuChunk>,
    hasard: &mut Hasard,
    posees: &mut Vec<[i32; 3]>,
) {
    let cols = colonnes(rangees);
    let Ok(lu) = host.read_columns(&ctx.dimension, &cols, Heightmap::MotionBlocking, (2, 1)) else { return };
    let mut climats = 0;
    // Les chunks où une colonne a vu tomber la neige à ce tic.
    let mut froids: HashSet<[i32; 2]> = HashSet::new();
    // Les chunks dont au moins une colonne a lu son air à ce tic : seuls eux peuvent dire que la
    // chute s'arrête (contre-revue passe 5, SOL-M1).
    let mut evalues: HashSet<[i32; 2]> = HashSet::new();
    // Les colonnes sous la cime d'un feuillu caduc de la nature, ou qui ont déjà une neige du mod au
    // sol sous une cime : leur sol est lu ensuite (revue E2).
    let mut sous_cimes: Vec<usize> = Vec::new();
    for (i, &(x, z)) in cols.iter().enumerate() {
        let (chunk, rz) = rangees[i / 16];
        let xl = (x - chunk[0] * 16) as usize;
        let Some(c) = chunks.get(&chunk).cloned() else { continue };
        let Some(Some(h)) = lu.bases.get(i).copied() else { continue };
        let (Some(b0), Some(b1), Some(b2)) = (bloc(&lu, i, 3, 0), bloc(&lu, i, 3, 1), bloc(&lu, i, 3, 2)) else {
            continue;
        };
        let (i0, i1, i2) = (lecture::info(host, b0), lecture::info(host, b1), lecture::info(host, b2));
        let cime = if &*i1.nom == NEIGE { &i0 } else { &i1 };
        if bit(c.neige_sous_feuillus[rz], xl) || (sol::feuillage_caduc(&cime.nom) && !cime.persistant) {
            sous_cimes.push(i);
        }
        let du_mod = bit(c.neige[rz], xl);
        let litiere_du_mod = bit(c.litiere[rz], xl);
        // Où est la neige, combien de couches, sur quoi elle repose, et ce qu'elle recouvrirait.
        let (y, couches, support): (i32, u8, &InfoBloc) = if &*i1.nom == NEIGE {
            (h - 1, i1.couches, &i0)
        } else if &*i2.nom == NEIGE {
            (h, i2.couches, &i1)
        } else if sol::la_neige_remplace(&i2.nom) || (&*i2.nom == LITIERE && litiere_du_mod) {
            (h, 0, &i1)
        } else {
            continue;
        };
        let k = Candidat { chunk, rz, xl, x, y, z, couches, support, du_mod, litiere_du_mod, sous_feuillus: false, chunk_lu: c };
        neiger_la_colonne(host, ici, ctx, chunks, hasard, posees, &mut climats, &mut froids, &mut evalues, k);
    }
    // Sous les cimes des feuillus caducs, la neige tombe aussi jusqu'au sol, entre les branches
    // (revue E2) : lu comme la litière (`MotionBlockingNoLeaves`, `sol::sol_sous_les_branches`).
    if !sous_cimes.is_empty() {
        let cols_sous: Vec<(i32, i32)> = sous_cimes.iter().map(|&i| cols[i]).collect();
        let dessous = SOUS_LES_BRANCHES as usize;
        let par_colonne = dessous + 1;
        let Ok(lu) = host.read_columns(&ctx.dimension, &cols_sous, Heightmap::MotionBlockingNoLeaves, (SOUS_LES_BRANCHES, 1))
        else {
            return fin_de_chute(ctx, rangees, chunks, &froids, &evalues);
        };
        for (j, &i) in sous_cimes.iter().enumerate() {
            let (x, z) = cols[i];
            let (chunk, rz) = rangees[i / 16];
            let xl = (x - chunk[0] * 16) as usize;
            let Some(c) = chunks.get(&chunk).cloned() else { continue };
            let Some(Some(h)) = lu.bases.get(j).copied() else { continue };
            let infos: Vec<_> =
                (0..par_colonne).filter_map(|k| bloc(&lu, j, par_colonne, k)).map(|s| lecture::info(host, s)).collect();
            if infos.len() != par_colonne {
                continue;
            }
            let Some(place) = place_sous_la_cime(&infos[..dessous]) else { continue };
            let (ici_bloc, support) = (&infos[place], &infos[place - 1]);
            let litiere_du_mod = bit(c.litiere[rz], xl);
            let couches = if &*ici_bloc.nom == NEIGE {
                ici_bloc.couches
            } else if sol::la_neige_remplace(&ici_bloc.nom) || (&*ici_bloc.nom == LITIERE && litiere_du_mod) {
                0
            } else {
                continue;
            };
            let y = h - dessous as i32 + place as i32;
            let du_mod = bit(c.neige_sous_feuillus[rz], xl);
            let k = Candidat { chunk, rz, xl, x, y, z, couches, support, du_mod, litiere_du_mod, sous_feuillus: true, chunk_lu: c };
            neiger_la_colonne(host, ici, ctx, chunks, hasard, posees, &mut climats, &mut froids, &mut evalues, k);
        }
    }
    fin_de_chute(ctx, rangees, chunks, &froids, &evalues);
}

/// La place de la neige au sol sous une cime (lecture de `SOUS_LES_BRANCHES` blocs sous la hauteur
/// sans feuillage, et un au-dessus) : l'indice d'une neige posée sur le sol, ou celui du bloc juste
/// au-dessus du sol (`sol::sol_sous_les_branches`). Une neige de deux couches et plus compte pour le
/// sol dans la carte des hauteurs : elle est trouvée comme sol, et c'est sa place.
fn place_sous_la_cime(dessous: &[InfoBloc]) -> Option<usize> {
    let noms: Vec<(&str, bool)> = dessous.iter().map(|b| (&*b.nom, b.air)).collect();
    // La neige se traverse vers le sol (`sol::traverse_vers_le_sol`) : sa place est au-dessus du sol.
    Some(sol::sol_sous_les_branches(&noms)? + 1)
}

/// Une colonne où la neige peut tenir : sur la cime ou le sol à découvert, ou au sol sous la cime
/// d'un feuillu caduc (`sous_feuillus`, revue E2).
struct Candidat<'a> {
    chunk: [i32; 2],
    rz: usize,
    xl: usize,
    x: i32,
    y: i32,
    z: i32,
    couches: u8,
    support: &'a InfoBloc,
    du_mod: bool,
    litiere_du_mod: bool,
    sous_feuillus: bool,
    chunk_lu: SolDuChunk,
}

/// Pose, épaissit ou fait fondre la neige d'une colonne (une seule règle pour la neige à découvert
/// et sous les cimes).
#[allow(clippy::too_many_arguments)]
fn neiger_la_colonne(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    ctx: &Contexte,
    chunks: &mut HashMap<[i32; 2], SolDuChunk>,
    hasard: &mut Hasard,
    posees: &mut Vec<[i32; 3]>,
    climats: &mut usize,
    froids: &mut HashSet<[i32; 2]>,
    evalues: &mut HashSet<[i32; 2]>,
    k: Candidat<'_>,
) {
    // Une neige que le mod n'a pas posée : seule celle d'un support naturel est la sienne (C7).
    if k.couches > 0 && !k.du_mod && !sol::support_naturel(&k.support.nom) {
        return;
    }
    // Rien à poser hors d'une précipitation, ni module coupé : la colonne nue est laissée (S4).
    if k.couches == 0 && (!ctx.pluie || !ctx.neige) {
        return;
    }
    let Candidat { chunk, rz, xl, x, y, z, couches, support, litiere_du_mod, .. } = k;
    let c = &k.chunk_lu;
    let pos = [x, y, z];
    let Some((t_amb, precipitation)) = air_au(host, ici, ctx, pos, climats) else { return };
    evalues.insert(chunk);
    let neige_ici = climat::neige_ici(precipitation, t_amb);
    if neige_ici {
        froids.insert(chunk);
    }
    // Une pièce chauffée suivie sous le toit garde son toit sans neige (C10) ; une neige déjà posée
    // ne s'y épaissit plus (contre-revue passe 5, SOL-m2).
    let toit_chauffe = neige_ici
        && crate::jeu::thermique::piece_suivie(&ctx.dimension, [x, y - 2, z]).is_some_and(|t| t > PIECE_CHAUFFEE);
    if couches == 0 && toit_chauffe {
        return;
    }
    let chute = if neige_ici && ctx.neige && !toit_chauffe {
        let derniere = c.vu.iter().copied().filter_map(date).max();
        sol::debut_de_chute(true, date(c.neige_depuis), ctx.debut_pluie, derniere).map(|d| {
            if let Some(c) = chunks.get_mut(&chunk) {
                c.neige_depuis = d;
            }
            ctx.game_time.saturating_sub(d)
        })
    } else {
        None
    };
    if couches == 0 && chute.is_none() {
        return;
    }
    // Première visite : la neige en place a pu fondre longtemps (C2).
    let ecoule = ecoule(ctx, c, rz).unwrap_or(i64::MAX);
    // Au plus 2 couches près d'une clôture : les voisines ne sont lues que si la chute en voudrait plus.
    let plafond = match chute {
        Some(d) if sol::couches_voulues(d, sol::COUCHES_MAX) > sol::COUCHES_PRES_D_UNE_CLOTURE.max(couches)
            && pres_d_une_cloture(host, ici, pos) =>
        {
            sol::COUCHES_PRES_D_UNE_CLOTURE
        }
        _ => sol::COUCHES_MAX,
    };
    let mut colonne = Colonne {
        couches,
        t_amb,
        chute,
        soleil: if climat::soleil(true, ctx.moment.heure, precipitation) {
            crate::domaine::jour::force_soleil(&ctx.moment.ciel, ctx.moment.heure)
        } else {
            0.0
        },
        lumiere_bloc: 0,
        plafond,
    };
    let tirage = hasard.fraction();
    let mut apres = sol::neige_apres(&colonne, ecoule, tirage);
    // La lumière des blocs n'est lue que si la colonne change, ou si une neige en place fond (un
    // feu proche la fait fondre plus vite) ; près d'une lumière forte, le tic aléatoire du jeu
    // fait déjà fondre la neige gelée (revue S4).
    if apres != couches || (couches > 0 && t_amb > 0.0) {
        colonne.lumiere_bloc = ici.brightness(host, LightLayer::Block, pos).unwrap_or(0).clamp(0, 15) as u8;
        apres = sol::neige_apres(&colonne, ecoule, tirage);
    }
    if apres == couches {
        return;
    }
    if couches == 0 {
        let dessous = [x, y - 1, z];
        let plein = ici.block_face_sturdy(host, dessous, BlockFace::Up, SupportType::Full).unwrap_or(false);
        let couches_dessous = (&*support.nom == NEIGE).then_some(support.couches);
        if !sol::porte_la_neige(&support.nom, plein, couches_dessous) {
            return;
        }
    }
    let ecrit = if apres == 0 {
        poser(host, ici, pos, AIR)
    } else {
        poser(host, ici, pos, &format!("{NEIGE}[layers={apres}]"))
    };
    if !ecrit {
        return;
    }
    if let Some(c) = chunks.get_mut(&chunk) {
        marquer(if k.sous_feuillus { &mut c.neige_sous_feuillus[rz] } else { &mut c.neige[rz] }, xl, apres > 0);
        // Les feuilles mortes du mod disparaissent sous la neige.
        if couches == 0 && litiere_du_mod {
            marquer(&mut c.litiere[rz], xl, false);
            ajouter(M::FeuillesRetirees, 1);
        }
    }
    if apres > couches {
        ajouter(M::CouchesPosees, (apres - couches) as u64);
        if posees.len() < 64 {
            posees.push(pos);
        }
    } else {
        ajouter(M::CouchesFondues, (couches - apres) as u64);
    }
}

/// Un chunk revu par temps sec, ou dont une colonne a lu son air sans y voir tomber la neige : la
/// chute s'arrête. Un chunk dont aucune colonne n'a été lue (budget du tic épuisé, eau, fleurs) garde
/// sa chute (contre-revue passe 5, SOL-M1).
fn fin_de_chute(
    ctx: &Contexte,
    rangees: &[Rangee],
    chunks: &mut HashMap<[i32; 2], SolDuChunk>,
    froids: &HashSet<[i32; 2]>,
    evalues: &HashSet<[i32; 2]>,
) {
    for &(chunk, _) in rangees {
        if chute_finie(ctx.pluie, evalues.contains(&chunk), froids.contains(&chunk))
            && let Some(c) = chunks.get_mut(&chunk)
        {
            c.neige_depuis = JAMAIS;
        }
    }
}

/// Les feuilles mortes : lues depuis le sol (`MotionBlockingNoLeaves` : sous le feuillage), le bloc
/// du sol, la place au-dessus, puis le feuillage jusqu'à `HAUTEUR_FEUILLAGE` blocs.
fn passer_les_feuilles(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    ctx: &Contexte,
    rangees: &[Rangee],
    chunks: &mut HashMap<[i32; 2], SolDuChunk>,
    hasard: &mut Hasard,
) {
    let date_du_jour = &ctx.moment.date;
    // L'été, rien ne bouge, sauf la litière du mod restée après un saut du calendrier, ou une rangée
    // dont la litière en place n'est pas encore adoptée : sans elles, pas de lecture.
    if date_du_jour.saison == Saison::Ete
        && rangees
            .iter()
            .all(|(k, rz)| chunks.get(k).is_none_or(|c| c.litiere[*rz] == 0 && bit(c.adoptee, *rz) && bit(c.adoptee_sous_branches, *rz)))
    {
        return;
    }
    let automne = sol::avancee_automne(date_du_jour).is_some();
    let cols = colonnes(rangees);
    // Sous la hauteur du jeu, de quoi traverser une branche ; au-dessus, en automne, le feuillage.
    let dessous = SOUS_LES_BRANCHES as usize;
    let hauteur = if automne { HAUTEUR_FEUILLAGE + 1 } else { 1 };
    let Ok(lu) = host.read_columns(&ctx.dimension, &cols, Heightmap::MotionBlockingNoLeaves, (SOUS_LES_BRANCHES, hauteur)) else {
        return;
    };
    let par_colonne = dessous + hauteur as usize;
    // Les rangées dont une colonne n'a pas pu être lue : elles n'adoptent pas leur litière à ce
    // passage (contre-revue passe 5, SOL-m3).
    let mut illisibles: HashSet<Rangee> = HashSet::new();
    for (i, &(x, z)) in cols.iter().enumerate() {
        let (chunk, rz) = rangees[i / 16];
        let xl = (x - chunk[0] * 16) as usize;
        let Some(c) = chunks.get(&chunk).cloned() else { continue };
        let Some(Some(h)) = lu.bases.get(i).copied() else {
            illisibles.insert((chunk, rz));
            continue;
        };
        let infos: Vec<_> = (0..dessous).filter_map(|k| bloc(&lu, i, par_colonne, k)).map(|s| lecture::info(host, s)).collect();
        if infos.len() != dessous {
            illisibles.insert((chunk, rz));
            continue;
        }
        let noms: Vec<(&str, bool)> = infos.iter().map(|b| (&*b.nom, b.air)).collect();
        let Some(k_terre) = sol::sol_sous_les_branches(&noms) else { continue };
        // Le sol est sous une branche quand il est plus bas que le bloc sous la hauteur du jeu.
        let sous_une_branche = k_terre + 1 < dessous;
        let Some(place) = bloc(&lu, i, par_colonne, k_terre + 1) else { continue };
        if !sol::sol_de_litiere(&infos[k_terre].nom) {
            continue;
        }
        let ici_bloc = lecture::info(host, place);
        let actuelle = if &*ici_bloc.nom == LITIERE {
            ici_bloc.couches
        } else if ici_bloc.air {
            0
        } else {
            // Une plante, une neige, un bloc posé : le mod n'y touche pas.
            continue;
        };
        // Au premier passage sur la rangée, la litière en place est celle de la génération du monde :
        // le mod l'adopte, elle disparaîtra en hiver (décision de Kolann du 16/12/2026). Une litière
        // posée ensuite par un joueur n'est pas adoptée, et reste (C7). Sous une branche, l'adoption a
        // son propre bit : ces colonnes n'étaient pas lues avant le 16/12/2026.
        let rangee_adoptee = if sous_une_branche { bit(c.adoptee_sous_branches, rz) } else { bit(c.adoptee, rz) };
        let du_mod = sol::litiere_adoptee(actuelle, bit(c.litiere[rz], xl), rangee_adoptee);
        if du_mod && !bit(c.litiere[rz], xl)
            && let Some(c) = chunks.get_mut(&chunk)
        {
            marquer(&mut c.litiere[rz], xl, true);
        }
        if actuelle > 0 && !du_mod {
            continue;
        }
        let graine = sol::graine_colonne(x, z);
        // En automne, les feuilles voulues : aucune hors d'un feuillage caduc à découvert au-dessus,
        // ni sous un feuillage posé par un joueur (C8).
        // Sous une branche, le bois de l'arbre se traverse jusqu'à son feuillage.
        let voulue = automne.then(|| {
            let au_dessus: Vec<_> = (k_terre + 2..par_colonne)
                .filter_map(|k| bloc(&lu, i, par_colonne, k))
                .map(|s| lecture::info(host, s))
                .collect();
            let au_dessus: Vec<_> = au_dessus
                .iter()
                .map(|b| sol::AuDessus { nom: &b.nom, air: b.air, persistant: b.persistant })
                .collect();
            if sol::sous_un_arbre_caduc(&au_dessus) { sol::litiere_voulue(date_du_jour, graine) } else { 0 }
        });
        let nettoyee = bit(c.nettoye[rz], xl) && date_du_jour.jour < c.nettoye_jusqu_a;
        let l = Litiere {
            actuelle,
            du_mod,
            voulue,
            nettoyee,
            saison: date_du_jour.saison,
            permise: sol::litiere_permise(date_du_jour),
        };
        let ecoule = ecoule(ctx, &c, rz).unwrap_or(0);
        let apres = sol::litiere_apres(&l, ecoule, hasard.fraction());
        if apres == actuelle {
            continue;
        }
        let pos = [x, h - dessous as i32 + k_terre as i32 + 1, z];
        let ecrit = if apres == 0 {
            poser(host, ici, pos, AIR)
        } else {
            poser(host, ici, pos, &format!("{LITIERE}[facing={},segment_amount={apres}]", sol::orientation(graine)))
        };
        if !ecrit {
            continue;
        }
        if let Some(c) = chunks.get_mut(&chunk) {
            marquer(&mut c.litiere[rz], xl, apres > 0);
        }
        if apres > actuelle {
            ajouter(M::FeuillesPosees, (apres - actuelle) as u64);
        } else {
            ajouter(M::FeuillesRetirees, (actuelle - apres) as u64);
        }
    }
    // Toutes les rangées lues ont adopté leur litière : la suivante posée par un joueur reste à lui.
    for &(chunk, rz) in rangees {
        if illisibles.contains(&(chunk, rz)) {
            continue;
        }
        if let Some(c) = chunks.get_mut(&chunk) {
            marquer_rangee(&mut c.adoptee, rz);
            marquer_rangee(&mut c.adoptee_sous_branches, rz);
        }
    }
}

/// La première neige posée près d'un joueur lui vaut, une fois, le conseil de la neige (E7).
fn conseiller(host: &mut dyn ServerHost, ici: LevelRef, joueurs: &[PlayerRef], posees: &[[i32; 3]], game_time: i64) {
    use crate::jeu::etat::JOUEUR;
    for j in joueurs {
        let uuid = j.uuid();
        {
            let e = etat_sol();
            if e.conseilles.contains(&uuid) || !peut_reessayer(e.essais_de_conseil.get(&uuid).copied(), game_time) {
                continue;
            }
        }
        let Some(p) = j.entity().position(host) else { continue };
        let proche = posees.iter().any(|q| {
            (q[0] - p[0].floor() as i32).abs().max((q[2] - p[2].floor() as i32).abs()) <= RAYON_CONSEIL
        });
        if !proche || j.level(host) != Some(ici) {
            continue;
        }
        let qui = Holder::Player(uuid);
        let Some(mut e) = serveur::lire(host, &JOUEUR, qui) else { continue };
        if !e.conseil_neige {
            // Noté donné seulement si la ligne est partie ; sinon, nouvel essai dans une seconde au
            // plus tôt, pas à chaque tic (une connexion pleine refuserait chaque essai).
            etat_sol().essais_de_conseil.insert(uuid, game_time);
            if j.tell(host, message("sol_conseil_neige", vec![])) != Ok(true) {
                continue;
            }
            e.conseil_neige = true;
            serveur::ecrire_si_change(host, &JOUEUR, qui, e);
        }
        let mut s = etat_sol();
        s.conseilles.insert(uuid);
        s.essais_de_conseil.remove(&uuid);
    }
}

/// Un nouvel essai du conseil est-il permis, le dernier datant de `dernier` ?
fn peut_reessayer(dernier: Option<i64>, game_time: i64) -> bool {
    dernier.is_none_or(|t| game_time - t >= ESSAI_DE_CONSEIL || game_time < t)
}

/// La part du sol couvert de neige autour du joueur (grille de 5 × 5 colonnes à ± 6 blocs), en pour
/// cent. Rien sous un toit, sous un feuillage ni sous terre (le ciel ne se voit pas de la tête) : la
/// réverbération est celle du dehors à découvert.
fn couverture(host: &mut dyn ServerHost, ici: LevelRef, dimension: &str, centre: [i32; 3]) -> u8 {
    let tete = [centre[0], centre[1] + 1, centre[2]];
    if !ici.can_see_sky(host, tete).unwrap_or(false) {
        return 0;
    }
    let colonnes: Vec<(i32, i32)> = (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dz| (centre[0] + dx * PAS_COUVERTURE, centre[2] + dz * PAS_COUVERTURE)))
        .collect();
    let Ok(lu) = host.read_columns(dimension, &colonnes, Heightmap::MotionBlocking, (2, 1)) else { return 0 };
    let mut lues = 0;
    let mut neigeuses = 0;
    for i in 0..colonnes.len() {
        if !matches!(lu.bases.get(i), Some(Some(_))) {
            continue;
        }
        lues += 1;
        let enneigee = [1, 2].iter().filter_map(|&k| bloc(&lu, i, 3, k)).any(|s| {
            matches!(&*lecture::info(host, s).nom, "minecraft:snow" | "minecraft:snow_block" | "minecraft:powder_snow")
        });
        neigeuses += enneigee as usize;
    }
    sol::part_couverte(neigeuses, lues)
}

/// La part du sol couvert de neige autour du joueur, en pour cent, pour son état (`EtatJoueur`) :
/// 0 hors de l'Overworld (F11) ou module coupé.
pub fn couverture_de(uuid: u128, dimension: &str) -> u8 {
    if dimension != OVERWORLD || !etat::reglages().modules.neige {
        return 0;
    }
    etat_sol().couvertures.get(&uuid).copied().unwrap_or(0)
}

/// Le serveur note l'air du joueur, chaque seconde (`serveur::tick_joueur`) : `/survie sol` et
/// `/survie meteo` le disent.
pub fn noter_ici(uuid: u128, t_amb: f32, precipitation: bool) {
    etat_sol().ici.insert(uuid, Ici { t_amb, precipitation });
}

/// L'air du joueur et s'il y neige (`climat::neige_ici`), s'il est connu.
pub fn air_du_joueur(uuid: u128) -> Option<(f32, bool, bool)> {
    etat_sol().ici.get(&uuid).map(|i| (i.t_amb, i.precipitation, climat::neige_ici(i.precipitation, i.t_amb)))
}

// ---------------------------------------------------------------- crochets

/// Hook `block_form` : le jeu va poser ou épaissir une neige, ou geler une eau, parce qu'il
/// précipite ou gèle sur un biome froid. L'air du mod décide (l'air d'une pièce suivie compris,
/// comme le gel du §8.5) : la neige est refusée là où il ne neige pas (`climat::neige_ici`), la
/// glace là où l'air est à 0 °C ou plus (C13). Climat inconnu (aucun joueur passé près d'ici) : le
/// jeu décide. Vrai si la forme du jeu est refusée.
pub fn forme_du_jeu_refusee(level: &dyn LevelHost, dimension: LevelDimension, pos: [i32; 3], vers: BlockState) -> bool {
    let debut = Instant::now();
    let r = etat::reglages();
    let nom = level.state_block(vers);
    let neige = r.modules.neige && nom == Some(NEIGE);
    let glace = r.modules.temperature && nom == Some("minecraft:ice");
    let mut refus = false;
    if neige || glace {
        let dimension = dimension.key().to_string();
        // La règle de l'air et de ce qui tombe ici (`meteo::pleut_ici`, par l'environnement) : une
        // rivière du désert ou la savane, sans précipitation, refusent la neige du jeu (contre-revue
        // passe 5, SOL-M2). Pour la glace, seule la température compte : l'air y est lu sans pluie.
        if let Some((t, env)) = lecture::temperature_au(&serveur::moment(), &dimension, pos, 15, neige) {
            refus = if neige { !climat::neige_ici(env.precipitation, t) } else { t >= 0.0 };
        }
        if neige {
            ajouter(M::NeigeDuJeu, 1);
            ajouter(M::NeigeDuJeuRefusee, refus as u64);
        } else {
            ajouter(M::GlaceDuJeuRefusee, refus as u64);
        }
    }
    ajouter(M::FormeAppels, 1);
    ajouter(M::FormeNanos, nanos_depuis(debut));
    refus
}

/// L'herbe sous la neige : le jeu la change en terre à son tic aléatoire dès que la neige dépasse
/// une couche (le hook `block_fade` n'est pas appelé pour elle, vu en jeu le 16/12/2026). Une part
/// attachée à `minecraft:grass_block` prend ce tic sous une neige de 2 à 4 couches à découvert ou
/// sous la cime d'un feuillu, que le module soit allumé ou non : la neige du mod peut rester après
/// qu'on l'a coupé (C12).
struct HerbeSousNeige;

#[mod_api::horizon_part]
impl mod_api::BlockPart for HerbeSousNeige {
    fn random_tick(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::RandomTickEvent) -> mod_api::Flow {
        let debut = Instant::now();
        let herbe = herbe_sous_la_neige(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
        let nanos = nanos_depuis(debut);
        ajouter(M::HerbeAppels, 1);
        ajouter(M::HerbeNanos, nanos);
        MESURES[M::PireHerbeNanos as usize].fetch_max(nanos, Ordering::Relaxed);
        match herbe {
            Herbe::HorsDeLaNeigeDuMod => mod_api::Flow::Continue,
            Herbe::Laissee => {
                ajouter(M::HerbeLaissee, 1);
                mod_api::Flow::Continue
            }
            Herbe::GardeeADecouvert | Herbe::GardeeSousUnFeuillu => {
                // Le « dont » d'abord : le bilan le lit après le total, il ne le dépasse jamais.
                ajouter(M::HerbeGardeeSousFeuillage, (herbe == Herbe::GardeeSousUnFeuillu) as u64);
                ajouter(M::HerbeGardee, 1);
                mod_api::Flow::Cancel
            }
        }
    }
}

/// Attache la part de l'herbe enneigée.
pub fn retenir(registrar: &mut dyn mod_api::Registrar) {
    let k = registrar.block_key(HERBE);
    registrar.block_part(k, HerbeSousNeige);
}

/// Ce que devient une herbe à son tic aléatoire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Herbe {
    /// Pas sous une neige de 2 à `COUCHES_MAX` couches : le jeu décide, rien n'est compté.
    HorsDeLaNeigeDuMod,
    /// Sous une telle neige, mais ni à découvert ni sous un feuillu (un toit) : le jeu décide, et la
    /// change en terre.
    Laissee,
    GardeeADecouvert,
    GardeeSousUnFeuillu,
}

/// Le jeu va donner son tic aléatoire à une herbe : la garder telle quelle sous une neige de 2 à
/// `COUCHES_MAX` couches à découvert ou sous la cime d'un feuillu (`sol::herbe_gardee_sous`).
fn herbe_sous_la_neige(level: &dyn LevelHost, pos: [i32; 3], avant: BlockState) -> Herbe {
    if level.state_block(avant) != Some(HERBE) {
        return Herbe::HorsDeLaNeigeDuMod;
    }
    let [x, y, z] = pos;
    let couches = level
        .block_state([x, y + 1, z])
        .filter(|&s| level.state_block(s) == Some(NEIGE))
        .and_then(|s| level.state_property(s, "layers"))
        .and_then(|c| c.parse::<u8>().ok());
    // Rien d'autre à lire sans neige du mod : le cas de presque toutes les herbes.
    if !sol::couches_du_mod(couches) {
        return Herbe::HorsDeLaNeigeDuMod;
    }
    // Le ciel au-dessus de la neige : une neige de quatre couches au plus ne cache pas le ciel. Sous
    // la cime d'un feuillu, où le mod pose aussi sa neige (revue E2), le feuillage atténue la lumière
    // du ciel : on monte alors jusqu'au ciel (`sol::ciel_par_le_feuillage`).
    if sol::herbe_gardee_sous(couches, level.brightness(LightLayer::Sky, [x, y + 2, z]) >= 15) {
        return Herbe::GardeeADecouvert;
    }
    let au_dessus = (0..sol::HAUTEUR_VERS_LE_CIEL as i32).map(|k| {
        let etat = level.block_state([x, y + 2 + k, z])?;
        let nom = level.state_block(etat)?;
        // `persistent` n'est lu que pour un feuillage.
        let persistant = nom.ends_with("_leaves") && level.state_property(etat, "persistent") == Some("true");
        Some(sol::AuDessus { nom, air: lecture::est_air(nom), persistant })
    });
    let voit_le_ciel = |k: usize| level.brightness(LightLayer::Sky, [x, y + 2 + k as i32, z]) >= 15;
    if sol::herbe_gardee_sous(couches, sol::ciel_par_le_feuillage(au_dessus, voit_le_ciel)) {
        Herbe::GardeeSousUnFeuillu
    } else {
        Herbe::Laissee
    }
}

/// Hook `mob_spawn_placement_check` : une bête d'herbage refusée par le jeu parce que l'herbe est
/// sous la neige du mod (2 à 4 couches) peut naître quand même, comme sur l'herbe nue. Vrai pour la
/// laisser naître.
pub fn naissance_sur_la_neige(host: &dyn mod_api::Host, level: LevelRef, kind: &str, pos: [i32; 3]) -> bool {
    if !BETES_D_HERBAGE.contains(&kind) {
        return false;
    }
    let neige = lecture::bloc_a(host, level, [pos[0], pos[1] - 1, pos[2]]).filter(|b| &*b.nom == NEIGE);
    let Some(neige) = neige else { return false };
    let herbe = lecture::bloc_a(host, level, [pos[0], pos[1] - 2, pos[2]]).is_some_and(|b| &*b.nom == HERBE);
    let lumiere = [LightLayer::Sky, LightLayer::Block]
        .iter()
        .map(|&l| level.brightness(host, l, pos).unwrap_or(0))
        .max()
        .unwrap_or(0)
        .clamp(0, 15) as u8;
    sol::apparition_sur_la_neige(Some(neige.couches), herbe, lumiere)
}

/// Une houe sur une litière posée sur l'herbe ou la terre : le jeu ne laboure pas sous elle. Le mod
/// retire la litière d'abord, le clic suivant laboure (F13). Vrai si le clic est pris.
pub fn houe_sur_litiere(
    host: &mut dyn ServerHost,
    joueur: PlayerRef,
    main: mod_api::Hand,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    if !stack.is_some_and(|s| s.item().id(host).ends_with("_hoe")) {
        return false;
    }
    let Some(level) = joueur.level(host) else { return false };
    // Le viseur traverse la litière, trop fine, et tombe sur le sol dessous (essai en jeu de la
    // passe 5) : un clic sur un sol que couvre une litière vise cette litière.
    let litiere = |p: [i32; 3]| lecture::bloc_a(host, level, p).is_some_and(|b| &*b.nom == LITIERE);
    let pos = if !litiere(pos) && litiere([pos[0], pos[1] + 1, pos[2]]) { [pos[0], pos[1] + 1, pos[2]] } else { pos };
    let est_litiere = litiere(pos);
    let sur_sol = lecture::bloc_a(host, level, [pos[0], pos[1] - 1, pos[2]]).is_some_and(|b| sol::sol_de_litiere(&b.nom));
    if !est_litiere || !sur_sol || !poser(host, level, pos, AIR) {
        return false;
    }
    // Ratisser se fait comme labourer : le bruit de la houe, un coup d'usure (contre-revue passe 5,
    // SOL-o1). Rien ne tombe : la houe ratisse, elle ne ramasse pas (une litière se cueille à la
    // main ou aux cisailles, comme dans le jeu).
    let centre = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    let _ = level.play_sound(host, "minecraft:item.hoe.till", centre, mod_api::SoundSource::Blocks, 1.0, 1.0);
    let emplacement = if main == mod_api::Hand::Off { mod_api::EquipmentSlot::OffHand } else { mod_api::EquipmentSlot::MainHand };
    let _ = mod_api::LivingRef::new(joueur.entity()).hurt_and_break(host, emplacement, 1);
    litiere_nettoyee(host, level, pos);
    true
}

/// Un joueur a retiré une litière en `pos` (cassée, ou à la houe) : rien ne repousse sur cette
/// colonne avant l'automne suivant (C9). Seulement dans l'Overworld, la seule dimension balayée.
pub fn litiere_nettoyee(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if level.dimension().id(host).is_none_or(|d| d != OVERWORLD) {
        return;
    }
    let chunk = [pos[0] >> 4, pos[2] >> 4];
    let Some(mut c) = serveur::lire(host, &SOL, Holder::Chunk(chunk)) else { return };
    let r = etat::reglages();
    let jour = etat::monde().jour();
    let jusqu_a = sol::prochain_automne(jour, r.jours_par_saison);
    // Des nettoyages plus anciens que l'automne passé ne comptent plus.
    if c.nettoye_jusqu_a <= jour {
        c.nettoye = [0; 16];
    }
    c.nettoye_jusqu_a = jusqu_a;
    let (xl, rz) = ((pos[0] & 15) as usize, (pos[2] & 15) as usize);
    marquer(&mut c.nettoye[rz], xl, true);
    marquer(&mut c.litiere[rz], xl, false);
    serveur::ecrire(host, &SOL, Holder::Chunk(chunk), c);
}

/// Un joueur a cassé le bloc `state` en `pos` : une litière nettoyée est notée.
pub fn bloc_casse(host: &mut dyn ServerHost, joueur: Option<PlayerRef>, pos: [i32; 3], nom: &str) {
    if nom != LITIERE {
        return;
    }
    if let Some(level) = joueur.and_then(|j| j.level(host)) {
        litiere_nettoyee(host, level, pos);
    }
}

/// Un changement entre l'air, la neige mince et la litière ne change rien à la chaleur : les trois
/// laissent passer l'air (`lecture::passable_dans`, la règle de la zone thermique). La zone ne
/// relit pas sa tranche pour lui. Une neige épaisse, qui fait paroi, la fait relire (F7).
pub fn change_sans_effet_thermique(level: &dyn LevelHost, avant: BlockState, apres: BlockState) -> bool {
    let leger = |s: BlockState| {
        level.state_block(s).is_some_and(|n| matches!(n, "minecraft:air" | NEIGE | LITIERE)) && lecture::passable_dans(level, s)
    };
    leger(avant) && leger(apres)
}

// ---------------------------------------------------------------- /survie sol

/// Le nombre de valeurs du bilan des opérateurs, autant que de `%s` dans sa phrase (vérifié par un
/// test).
const ARGUMENTS_DU_BILAN: usize = 23;

/// Ce que montre `/survie sol` au joueur (E11) : l'air ici et ce qui tombe, la neige sous ses pieds,
/// les feuilles mortes de la saison, et quand la neige tient. Les lignes, dans l'ordre.
pub fn pour_le_joueur(host: &mut dyn ServerHost, joueur: PlayerRef) -> Vec<Text> {
    let r = etat::reglages();
    let uuid = joueur.uuid();
    let mut lignes = Vec::with_capacity(4);
    lignes.push(match air_du_joueur(uuid) {
        // La même ligne que `/survie meteo`, à une décimale (revue E12 : une seule règle).
        Some((t, precipitation, neige)) => crate::jeu::commandes::ici_maintenant(t, precipitation, neige, 1),
        None => message("sol_ici_inconnu", vec![]),
    });
    let level = joueur.level(host);
    let dimension = level.and_then(|l| l.dimension().id(host)).map(|d| d.to_string()).unwrap_or_default();
    if r.modules.neige {
        let pieds = joueur.entity().position(host).map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
        let couches = match (level, pieds) {
            (Some(l), Some(p)) => [p, [p[0], p[1] - 1, p[2]]]
                .iter()
                .find_map(|q| lecture::bloc_a(host, l, *q).filter(|b| &*b.nom == NEIGE).map(|b| b.couches))
                .unwrap_or(0),
            _ => 0,
        };
        let part = couverture_de(uuid, &dimension);
        lignes.push(message("sol_epaisseur", vec![Text::literal(couches.to_string()), Text::literal(part.to_string())]));
    } else {
        lignes.push(message("sol_neige_coupee", vec![]));
    }
    let feuilles = if !r.modules.feuilles || !r.modules.saisons {
        "sol_feuilles_coupees"
    } else {
        match serveur::date_du_jour().0.saison {
            Saison::Automne => "sol_feuilles_automne",
            Saison::Ete => "sol_feuilles_ete",
            Saison::Hiver | Saison::Printemps => "sol_feuilles_decomposition",
        }
    };
    lignes.push(message(feuilles, vec![]));
    lignes.push(message("sol_conseil_neige", vec![]));
    lignes
}

/// Ce que `/survie sol` montre aux opérateurs (S10) : ce que le sol a fait, ce qu'il coûte, et le
/// temps des deux crochets.
pub fn bilan() -> Text {
    let r = etat::reglages();
    let tics = mesure(M::Tics);
    let moyenne = if tics == 0 { 0.0 } else { mesure(M::Nanos) as f32 / tics as f32 / 1000.0 };
    let n = |m: M| Text::literal(mesure(m).to_string());
    let micro = |m: M| Text::literal((mesure(m) / 1000).to_string());
    let modules = |b: bool| message(if b { "sol_allume" } else { "sol_coupe" }, vec![]);
    // Lu avant le total, qui est compté après lui : jamais plus que le total.
    let dont = mesure(M::HerbeGardeeSousFeuillage).min(mesure(M::HerbeGardee));
    let valeurs = vec![
        modules(r.modules.neige),
        modules(r.modules.feuilles),
        n(M::CouchesPosees),
        n(M::CouchesFondues),
        n(M::FeuillesPosees),
        n(M::FeuillesRetirees),
        n(M::NeigeDuJeuRefusee),
        n(M::NeigeDuJeu),
        n(M::GlaceDuJeuRefusee),
        n(M::HerbeGardee),
        Text::literal(dont.to_string()),
        n(M::HerbeLaissee),
        n(M::Rangees),
        n(M::Tics),
        crate::jeu::format::nombre_texte(moyenne, 1),
        micro(M::PireNanos),
        n(M::Lents),
        n(M::TresLents),
        n(M::FormeAppels),
        micro(M::FormeNanos),
        n(M::HerbeAppels),
        micro(M::HerbeNanos),
        micro(M::PireHerbeNanos),
    ];
    debug_assert_eq!(valeurs.len(), ARGUMENTS_DU_BILAN);
    message("sol_bilan", valeurs)
}

/// Le joueur part : sa part de neige, son air et son curseur sont oubliés.
pub fn oublier(uuid: u128) {
    let mut e = etat_sol();
    e.couvertures.remove(&uuid);
    e.curseurs.remove(&uuid);
    e.ici.remove(&uuid);
    e.conseilles.remove(&uuid);
    e.essais_de_conseil.remove(&uuid);
}

/// Le serveur s'arrête : tout visait ce monde-là.
/// Une rangée vue il y a moins de `REVUE_MIN` tics ; une horloge remise en arrière ne compte pas
/// (contre-revue passe 5, SOL-m1).
fn revue_recente(game_time: i64, vu: i64) -> bool {
    (0..REVUE_MIN).contains(&game_time.saturating_sub(vu))
}

/// La chute de neige d'un chunk s'arrête-t-elle ? Par temps sec, oui ; sinon seulement si une de ses
/// colonnes a lu son air (`evalue`) sans y voir tomber la neige (`froid`).
fn chute_finie(pluie: bool, evalue: bool, froid: bool) -> bool {
    !pluie || (evalue && !froid)
}

pub fn oublier_le_monde() {
    *etat_sol() = Etat::default();
    // Les compteurs de `/survie sol` repartent de zéro au monde suivant (contre-revue passe 5, SOL-M3).
    for m in &MESURES {
        m.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(nom: &str, couches: u8) -> InfoBloc {
        InfoBloc {
            nom: std::sync::Arc::from(nom),
            air: nom == AIR,
            passable: nom == AIR,
            ouvert: false,
            allume: false,
            bougies: 0,
            couches,
            persistant: false,
        }
    }

    /// Contre-revue passe 5, SOL-M1 et SOL-m1.
    #[test]
    fn la_chute_ne_s_arrete_que_sur_une_colonne_lue_et_l_horloge_peut_reculer() {
        assert!(chute_finie(false, false, false), "temps sec");
        assert!(!chute_finie(true, false, false), "aucune colonne lue : la chute continue");
        assert!(chute_finie(true, true, false));
        assert!(!chute_finie(true, true, true));
        assert!(revue_recente(1_000, 900));
        assert!(!revue_recente(1_000, 800));
        assert!(!revue_recente(1_000, 1_100), "horloge remise en arrière");
        assert!(!revue_recente(i64::MIN, i64::MAX));
    }

    /// Revue E2 : la place de la neige au sol sous une cime, branche traversée.
    #[test]
    fn la_neige_sous_la_cime_tombe_sur_le_sol() {
        // Sol d'herbe, air, puis la hauteur sans feuillage juste au-dessus.
        let nu = [b("minecraft:dirt", 0), b(HERBE, 0), b(AIR, 0)];
        assert_eq!(place_sous_la_cime(&nu), Some(2));
        // Sous une branche : la hauteur s'arrête au bois, le sol est plus bas.
        let branche = [b(HERBE, 0), b(AIR, 0), b(AIR, 0), b("minecraft:oak_log", 0)];
        assert_eq!(place_sous_la_cime(&branche), Some(1));
        // Une neige épaisse compte pour le sol : sa place est la sienne.
        let neige = [b("minecraft:dirt", 0), b(HERBE, 0), b(NEIGE, 3)];
        assert_eq!(place_sous_la_cime(&neige), Some(2));
        // Une litière du mod est une place, pas un sol.
        let litiere = [b(HERBE, 0), b(LITIERE, 2)];
        assert_eq!(place_sous_la_cime(&litiere), Some(1));
        // Rien que de l'arbre et de l'air : pas de sol lu.
        assert_eq!(place_sous_la_cime(&[b(AIR, 0), b("minecraft:oak_log", 0)]), None);
        assert_eq!(place_sous_la_cime(&[b(NEIGE, 2)]), None);
    }

    #[test]
    fn le_conseil_refuse_se_retente_au_plus_une_fois_par_seconde() {
        assert!(peut_reessayer(None, 1_000));
        assert!(!peut_reessayer(Some(1_000), 1_001));
        assert!(!peut_reessayer(Some(1_000), 1_000 + ESSAI_DE_CONSEIL - 1));
        assert!(peut_reessayer(Some(1_000), 1_000 + ESSAI_DE_CONSEIL));
        // Une horloge remise en arrière ne bloque pas le conseil.
        assert!(peut_reessayer(Some(1_000), 10));
    }

    #[test]
    fn le_budget_ne_depend_pas_du_nombre_de_joueurs() {
        assert_eq!(rangees_par_joueur(1), RANGEES_MAX);
        assert_eq!(rangees_par_joueur(2), 1);
        assert_eq!(rangees_par_joueur(3), 1);
        assert_eq!(rangees_par_joueur(50), 1, "au moins une rangée chacun, le départ tourne");
        assert_eq!(rangees_par_joueur(0), RANGEES_MAX);
        // 49 chunks de 16 rangées, 3 par tic : un joueur seul revoit tout en un peu plus de 13 s.
        let tour = ORDRE.len() * 16 / RANGEES_MAX;
        assert!((250..280).contains(&tour), "{tour}");
        const { assert!(REVUE_MIN < (49 * 16 / RANGEES_MAX) as i64) };
    }

    #[test]
    fn les_chunks_proches_passent_d_abord() {
        assert_eq!(ORDRE.len(), 49);
        assert_eq!(ORDRE[0], (0, 0));
        assert!(ORDRE[1..5].iter().all(|&(x, z)| x.abs() + z.abs() == 1));
        assert!(matches!(ORDRE[48], (3 | -3, 3 | -3)));
        let toutes: HashSet<(i32, i32)> = ORDRE.iter().copied().collect();
        assert_eq!(toutes.len(), 49, "chaque chunk une fois");
    }

    #[test]
    fn les_colonnes_d_une_rangee_sont_celles_du_chunk() {
        let c = colonnes(&[([2, -1], 5)]);
        assert_eq!(c.len(), 16);
        assert_eq!(c[0], (32, -11));
        assert_eq!(c[15], (47, -11));
        let mut m = 0u16;
        marquer(&mut m, 15, true);
        marquer(&mut m, 3, true);
        assert!(bit(m, 15) && bit(m, 3) && !bit(m, 4));
        marquer(&mut m, 15, false);
        assert!(!bit(m, 15));
    }

    #[test]
    fn les_mesures_sont_toutes_comptees() {
        assert_eq!(NOMBRE_DE_MESURES, 21);
        ajouter(M::FormeAppels, 2);
        assert!(mesure(M::FormeAppels) >= 2);
    }

    #[test]
    fn les_textes_du_sol_sont_dans_les_deux_langues() {
        for langue in ["fr_fr", "en_us"] {
            let chemin = format!("{}/assets/realistic_survival/lang/{langue}.json", env!("CARGO_MANIFEST_DIR"));
            let texte = std::fs::read_to_string(&chemin).unwrap_or_default();
            for cle in [
                "sol_bilan",
                "sol_allume",
                "sol_coupe",
                "sol_ici",
                "sol_ici_inconnu",
                "sol_tombe_neige",
                "sol_tombe_pluie",
                "sol_tombe_rien",
                "sol_epaisseur",
                "sol_neige_coupee",
                "sol_feuilles_automne",
                "sol_feuilles_decomposition",
                "sol_feuilles_ete",
                "sol_feuilles_coupees",
                "sol_conseil_neige",
            ] {
                let cle = format!("\"message.realistic_survival.{cle}\"");
                assert!(texte.contains(&cle), "{cle} manque dans {langue}");
            }
            // Autant de trous que `bilan` donne de valeurs.
            let ligne = texte.lines().find(|l| l.contains("\"message.realistic_survival.sol_bilan\"")).unwrap_or_default();
            assert_eq!(ligne.matches("%s").count(), ARGUMENTS_DU_BILAN, "{langue}");
            // Une espace insécable entre le nombre et l'unité (E12).
            let ici = texte.lines().find(|l| l.contains("\"message.realistic_survival.sol_ici\"")).unwrap_or_default();
            assert!(ici.contains("%s\u{a0}°C"), "{langue} : {ici}");
        }
        let fr = std::fs::read_to_string(format!("{}/assets/realistic_survival/lang/fr_fr.json", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_default();
        let conseil = fr.lines().find(|l| l.contains("sol_conseil_neige")).unwrap_or_default();
        assert!(conseil.contains("0\u{a0}°C\u{a0};"), "{conseil}");
    }
}
