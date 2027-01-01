//! L'eau de mer (§8.5 et §9.2, décision de Kolann du 14/12/2026 : « l'eau salée gèle avec 10° de
//! différence donc à -10° au lieu de 0° ; ce doit être des blocs différents » puis « fait un vrai
//! fluide salé »).
//!
//! **14/12/2026 : conversion arrêtée, retour à l'eau du jeu.** En jeu, le joueur traverse l'eau de
//! mer du mod comme de l'air : voir `convertir`. Ce qui suit décrit la voie essayée.
//!
//! Le mod déclare un fluide du monde, `realistic_survival:sea_water` (source et écoulement, bloc
//! liquide, seau). Il entre dans le tag `minecraft:water` (`data/minecraft/tags/fluid/water.json`) :
//! le jeu le traite alors comme l'eau pour la nage, la noyade, les poissons, les bateaux et le feu.
//! Sa teinte est dans `data/realistic_survival/horizon/fluid/sea_water.json`.
//!
//! Les océans se convertissent au chargement de chaque chunk, mondes déjà créés compris : dans les
//! colonnes de biome océanique (`#minecraft:is_ocean`), l'eau du jeu, sources et écoulements, du fond
//! (`OceanFloor`) jusqu'au niveau de la mer, devient eau de mer au même niveau. Une seule fois par
//! chunk : une pièce jointe le marque (`etat::MER`). Le chargement ne fait que mettre le chunk en
//! file ; le tic du niveau en examine et en convertit un nombre borné.
//!
//! Limites admises : les blocs gorgés d'eau (algues, herbes marines, coraux, escaliers immergés)
//! gardent de l'eau douce, l'API ne sait pas les remplir d'un autre fluide ; l'eau d'une colonne
//! dont le biome n'est pas océanique (plage, embouchure de rivière) reste douce ; un chunk déchargé
//! avant son tour, ou perdu quand la file est pleine, se convertit à son prochain chargement.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEdit, BlockRun, BlockState, Holder, Host, HostBlockStates, LevelRef, ServerHost,
    StateConstraint, StatePredicate,
};

use crate::jeu::etat::{MER, MerConvertie, VERSION_MER, verrou};

/// Le nom du fluide déclaré par le mod (`realistic_survival:` est ajouté par le jeu).
pub const CHEMIN: &str = "sea_water";
/// Le fluide source, et son bloc liquide.
pub const FLUIDE: &str = "realistic_survival:sea_water";
/// Le fluide qui s'écoule.
pub const FLUIDE_COULANT: &str = "realistic_survival:flowing_sea_water";
/// Le bloc liquide (sources et écoulements, propriété `level` comme l'eau).
pub const BLOC: &str = "realistic_survival:sea_water";

/// Au plus tant de chunks examinés à chaque tic d'une dimension (lecture de la marque et de 16
/// biomes chacun).
const EXAMENS_PAR_TIC: usize = 8;
/// Au plus tant de chunks convertis à chaque tic d'une dimension : chacun est une écriture en bloc
/// et un envoi du chunk entier aux joueurs proches.
const CONVERSIONS_PAR_TIC: usize = 2;
/// Au plus tant de chunks en attente : au-delà, le chunk attend son prochain chargement.
const FILE_MAX: usize = 16_384;
/// Les valeurs de la propriété `level` d'un bloc liquide : 0 la source, 1 à 7 l'écoulement, 8 à 15
/// l'eau qui tombe.
const NIVEAUX: u32 = 16;
/// Dimensions sans mer : leurs chunks ne passent pas par la file.
const SANS_MER: [&str; 2] = ["minecraft:the_nether", "minecraft:the_end"];

/// Le fluide est-il de l'eau de mer, source ou écoulement ?
pub fn est_eau_de_mer(fluide: &str) -> bool {
    fluide == FLUIDE || fluide == FLUIDE_COULANT
}

/// Déclare le fluide, au chargement du mod : il coule comme l'eau du jeu (un pas tous les 5 tics,
/// sept blocs de portée) et deux sources en font une troisième, comme l'eau. Le seau suit.
pub fn declarer(registrar: &mut dyn mod_api::Registrar) {
    let mut fluide = mod_api::WorldFluid::default();
    fluide.tick_delay = 5;
    fluide.drop_off = 1;
    fluide.slope_find_distance = 4;
    fluide.source_conversion = true;
    fluide.bucket = true;
    registrar.declare_world_fluid(CHEMIN, fluide);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Comptes {
    /// Chunks examinés.
    pub examines: u64,
    /// Chunks convertis et marqués.
    pub convertis: u64,
    /// Blocs d'eau devenus eau de mer.
    pub blocs: u64,
    /// Chunks laissés faute de place dans la file.
    pub perdus: u64,
}

#[derive(Default)]
struct File {
    par_dimension: HashMap<String, VecDeque<[i32; 2]>>,
    total: usize,
}

static FILE: LazyLock<Mutex<File>> = LazyLock::new(|| Mutex::new(File::default()));
static COMPTES: Mutex<Comptes> = Mutex::new(Comptes { examines: 0, convertis: 0, blocs: 0, perdus: 0 });
/// Une ligne de journal par cause, une fois par démarrage.
static DIT_FILE_PLEINE: AtomicBool = AtomicBool::new(false);
static DIT_BLOC_INTROUVABLE: AtomicBool = AtomicBool::new(false);

fn dire_une_fois(drapeau: &AtomicBool, texte: &str) {
    if !drapeau.swap(true, Ordering::Relaxed) {
        crate::jeu::serveur::journal(texte);
    }
}

/// Hook `chunk_load` : le chunk attend son tour dans la file de sa dimension.
pub fn chunk_charge(dimension: &str, chunk: [i32; 2]) {
    if SANS_MER.contains(&dimension) {
        return;
    }
    let mut f = verrou(&FILE);
    if f.total >= FILE_MAX {
        drop(f);
        verrou(&COMPTES).perdus += 1;
        dire_une_fois(
            &DIT_FILE_PLEINE,
            "eau de mer : file pleine, des chunks attendront leur prochain chargement",
        );
        return;
    }
    f.total += 1;
    f.par_dimension.entry(dimension.to_string()).or_default().push_back(chunk);
}

/// Prend au plus `n` chunks de la file de la dimension `ici` ; oublie les files des dimensions qui
/// ne sont plus chargées.
fn prendre(host: &dyn Host, ici: LevelRef, n: usize) -> Option<(String, Vec<[i32; 2]>)> {
    let mut f = verrou(&FILE);
    if f.total == 0 {
        return None;
    }
    let mut trouvee = None;
    let mut parties = Vec::new();
    for d in f.par_dimension.keys() {
        match host.level(d) {
            Some(l) if l == ici => trouvee = Some(d.clone()),
            None => parties.push(d.clone()),
            Some(_) => {}
        }
    }
    for d in parties {
        if let Some(q) = f.par_dimension.remove(&d) {
            f.total = f.total.saturating_sub(q.len());
        }
    }
    let dimension = trouvee?;
    let q = f.par_dimension.get_mut(&dimension)?;
    let lot: Vec<[i32; 2]> = q.drain(..n.min(q.len())).collect();
    f.total = f.total.saturating_sub(lot.len());
    Some((dimension, lot))
}

/// Remet en tête de la file des chunks qui n'ont pas eu leur tour.
fn remettre(dimension: &str, reste: &[[i32; 2]]) {
    let mut f = verrou(&FILE);
    let q = f.par_dimension.entry(dimension.to_string()).or_default();
    for c in reste.iter().rev() {
        q.push_front(*c);
    }
    f.total += reste.len();
}

/// Les seize états de `vers` qui remplacent, au même niveau, les seize états de `de` (filtres).
/// None si un des deux blocs manque.
fn palette(host: &dyn Host, de: &str, vers: &str) -> Option<(Vec<BlockState>, Vec<StatePredicate>)> {
    let source = host.block_key(de)?;
    let meta = host.block_states();
    let mut etats = Vec::with_capacity(NIVEAUX as usize);
    let mut filtres = Vec::with_capacity(NIVEAUX as usize);
    for n in 0..NIVEAUX {
        etats.push(host.block_state_id(&format!("{vers}[level={n}]"))?);
        filtres.push(
            StatePredicate::block(&meta, source, &[StateConstraint::new("level", n.to_string())])
                .ok()?,
        );
    }
    Some((etats, filtres))
}

/// Bas et haut du monde du jeu (surface) : le retour balaie toute la hauteur, l'eau de mer a pu
/// couler ou être versée au seau plus haut ou plus bas que la mer d'origine.
const BAS: i32 = -64;
const HAUT: i32 = 320;

/// Les courses du retour : dans chacune des 256 colonnes du chunk, sur toute la hauteur, l'eau de
/// mer de niveau `n` redevient l'eau du jeu de niveau `n`.
fn courses_retour(chunk: [i32; 2], niveaux: u32) -> Vec<BlockRun> {
    let (x0, z0) = (chunk[0] << 4, chunk[1] << 4);
    let mut r = Vec::with_capacity(256 * niveaux as usize);
    for dx in 0..16 {
        for dz in 0..16 {
            for n in 0..niveaux {
                r.push(BlockRun {
                    x: x0 + dx,
                    z: z0 + dz,
                    y: BAS,
                    height: (HAUT - BAS) as u32,
                    surface: None,
                    block: n,
                    only: Some(n),
                });
            }
        }
    }
    r
}

/// Ce que l'examen d'un chunk a donné.
enum Examen {
    /// Rien à faire : jamais converti, déjà rendu, ou illisible pour l'instant.
    Rien,
    /// Rendu : tant de blocs redevenus eau du jeu.
    Converti(u64),
}

/// Retour à l'eau du jeu (14/12/2026). Essai en jeu : le joueur traverse l'eau de mer du mod comme
/// de l'air (ni nage, ni noyade, chute jusqu'au fond). La doc d'Horizon le dit : un fluide de mod
/// n'est dans aucun tag que lisent les entités, et l'ajouter au tag `minecraft:water` ne suffit pas.
/// La conversion des océans est donc arrêtée, et chaque chunk qu'elle avait marqué rend son eau de
/// mer à l'eau du jeu, puis est marqué « rendu » (version 0). Le fluide reste déclaré, sinon ses
/// blocs deviendraient inconnus au chargement. Le code de la conversion est gardé à part
/// (`atelier/mer-conversion-v1.rs`).
fn convertir(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    dimension: &str,
    chunk: [i32; 2],
    ecriture: &mut Option<Option<(Vec<BlockState>, Vec<StatePredicate>)>>,
) -> Examen {
    let holder = Holder::Chunk(chunk);
    match MER.get_existing(host.attachments(), holder) {
        Ok(Some(m)) if m.version >= VERSION_MER => {}
        // Jamais converti, déjà rendu, ou illisible : on ne touche à rien.
        _ => return Examen::Rien,
    }
    let (x0, z0) = (chunk[0] << 4, chunk[1] << 4);
    if !ici.is_loaded(host, [x0, 62, z0]) {
        return Examen::Rien;
    }
    let Some((etats, filtres)) = ecriture.get_or_insert_with(|| palette(host, BLOC, "minecraft:water")).clone() else {
        dire_une_fois(
            &DIT_BLOC_INTROUVABLE,
            "eau de mer : le bloc realistic_survival:sea_water manque, rien n'est rendu",
        );
        return Examen::Rien;
    };
    let edit = BlockEdit { palette: etats, filters: filtres, runs: courses_retour(chunk, NIVEAUX) };
    let changes = match host.edit_blocks(dimension, &edit) {
        Ok(n) => n,
        Err(e) => {
            crate::jeu::serveur::journal(&format!(
                "eau de mer : retour du chunk {} {} laissé ({e})",
                chunk[0], chunk[1]
            ));
            return Examen::Rien;
        }
    };
    if let Err(e) = MER.set(host.attachments(), holder, MerConvertie { version: 0 }) {
        crate::jeu::serveur::journal(&format!(
            "eau de mer : chunk {} {} rendu mais pas marqué ({e:?})",
            chunk[0], chunk[1]
        ));
    }
    Examen::Converti(changes)
}

/// Tic du niveau `ici` : examine et convertit une part bornée de la file de sa dimension.
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    let Some((dimension, lot)) = prendre(host, ici, EXAMENS_PAR_TIC) else {
        return;
    };
    let mut ecriture = None;
    let mut convertis = 0;
    let mut examines = 0;
    for (i, &chunk) in lot.iter().enumerate() {
        if convertis >= CONVERSIONS_PAR_TIC {
            remettre(&dimension, &lot[i..]);
            break;
        }
        examines += 1;
        if let Examen::Converti(n) = convertir(host, ici, &dimension, chunk, &mut ecriture) {
            convertis += 1;
            let mut c = verrou(&COMPTES);
            c.convertis += 1;
            c.blocs += n;
        }
    }
    verrou(&COMPTES).examines += examines;
}

/// Chunks examinés, convertis, blocs changés et chunks perdus, depuis le démarrage du serveur.
pub fn comptes() -> Comptes {
    *verrou(&COMPTES)
}

/// Le serveur s'arrête : la file visait ce monde-là.
pub fn oublier_le_monde() {
    *verrou(&FILE) = File::default();
    *verrou(&COMPTES) = Comptes::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_retour_balaie_tout_le_chunk_a_chaque_niveau() {
        let r = courses_retour([1, -2], NIVEAUX);
        assert_eq!(r.len(), 256 * NIVEAUX as usize);
        assert!(r.iter().all(|c| (16..32).contains(&c.x) && (-32..-16).contains(&c.z)));
        assert!(r.iter().all(|c| c.y == BAS && c.height == (HAUT - BAS) as u32 && c.block == c.only.unwrap()));
    }

    #[test]
    fn le_fluide_se_reconnait_source_et_ecoulement() {
        assert!(est_eau_de_mer(FLUIDE) && est_eau_de_mer(FLUIDE_COULANT));
        assert!(!est_eau_de_mer("minecraft:water") && !est_eau_de_mer("minecraft:flowing_water"));
        assert_eq!(FLUIDE, format!("realistic_survival:{CHEMIN}"));
        assert_eq!(FLUIDE_COULANT, format!("realistic_survival:flowing_{CHEMIN}"));
    }

    #[test]
    fn la_file_est_bornee_et_rend_ce_qui_n_a_pas_eu_son_tour() {
        oublier_le_monde();
        chunk_charge("minecraft:the_nether", [0, 0]);
        assert_eq!(verrou(&FILE).total, 0, "pas de mer dans le Nether");
        remettre("essai:monde", &[[1, 1], [2, 2]]);
        {
            let f = verrou(&FILE);
            assert_eq!(f.total, 2);
            assert_eq!(f.par_dimension["essai:monde"], VecDeque::from([[1, 1], [2, 2]]));
        }
        oublier_le_monde();
    }
}
