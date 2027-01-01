//! Adaptateur de la simulation thermique (ADR 0005) : une zone de blocs par joueur, lue par tranches.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mod_api::{Host, LevelRef, ServerHost};

use crate::domaine::thermique::{
    Air, Bloc, Conditions, Famille, LecteurThermique, Zone, bloc_du_nom,
};
use crate::jeu::lecture::bloc_a;

/// Taille de la zone : 12 blocs de chaque côté, 6 sous les pieds, 12 au-dessus.
pub const DIMENSIONS: [usize; 3] = [25, 19, 25];
const DECALAGE: [i32; 3] = [12, 6, 12];
/// Écart au centre au-delà duquel la zone se recentre.
const RECENTRER_APRES: i32 = 4;
/// Au-delà de cet écart (saut, téléportation), la zone est relue en entier.
const RELIRE_APRES: i32 = 10;
/// Deux lectures complètes, tous joueurs confondus, sont espacées d'au moins un tick : un groupe qui
/// vole en élytres ou passe des portails ne relit pas dix zones dans le même tick.
const ECART_LECTURES: Duration = Duration::from_millis(50);
/// Une zone que le joueur n'a pas fait avancer depuis une minute est oubliée.
const OUBLI: Duration = Duration::from_secs(60);
/// Bornes de l'air rendu au ressenti (°C), comme celles des réglages de température.
const AIR_MIN: f32 = crate::domaine::thermique::T_INTERNE_MIN;
const AIR_MAX: f32 = crate::domaine::thermique::T_INTERNE_MAX;

/// Ce que le mod a mesuré de la simulation, pour les opérateurs.
#[derive(Clone, Copy, Debug, Default)]
struct Mesures {
    /// Durée de la dernière lecture complète d'une zone (ms).
    lecture_ms: f32,
    /// Durée moyenne d'une seconde de simulation d'un joueur (tranche relue et pas), en ms, lissée.
    seconde_ms: f32,
    /// Secondes sautées faute de pouvoir relire la zone (joueur trop rapide, lectures déjà faites ce tick).
    sautees: u64,
    /// Lectures complètes faites depuis le démarrage (arrivée, saut, téléportation).
    lectures: u64,
    /// Blocs changés signalés par le jeu (`block_changed`) dans une zone suivie.
    blocs_signales: u64,
    /// Secondes demandées, et celles refusées faute de conditions finies.
    appels: u64,
    non_finies: u64,
}

/// Où se tient le joueur, vu par la simulation.
#[derive(Clone, Copy, Debug)]
enum Ici {
    Air(Air),
    Eau,
    Bloc,
}

struct ZoneJoueur {
    zone: Zone,
    dimension: String,
    tranche: usize,
    /// Secondes depuis la dernière tranche du balayage de sécurité.
    attente_balayage: u32,
    /// Dernières conditions et position de la tête : pour avancer la zone pendant une nuit (O8 d).
    conditions: Option<Conditions>,
    tete: [i32; 3],
    /// Tranches à relire en priorité (bloc cassé, clic droit sur un bloc).
    a_relire: Vec<usize>,
    ici: Option<Ici>,
    ciel: bool,
    t_dehors: f32,
    /// Évolution de la température de la pièce sur la dernière minute de jeu, en °C.
    tendance: f32,
    /// Température de la pièce aux dernières secondes (une par seconde, une minute au plus) ; vidée
    /// hors d'une pièce close, quand la pièce change et après une nuit.
    historique: VecDeque<f32>,
    /// La pièce de cet historique, reconnue à son volume.
    volume_suivi: u32,
    /// L'air des pièces est parti de l'air du lieu (lot C) : une zone neuve l'attend.
    air_pret: bool,
    vu: Instant,
}

#[derive(Default)]
struct Etat {
    zones: HashMap<u128, ZoneJoueur>,
    mesures: Mesures,
    derniere_lecture: Option<Instant>,
    /// L'air des cases des pièces closes, par dimension (lot C, revues F3 et F4) : partagé par les
    /// zones qui voient la même pièce, gardé quand une zone est retirée, repris par celle qui la
    /// recouvre. Seules les cases dont l'air diffère de celui du lieu y sont.
    airs: HashMap<String, HashMap<[i32; 3], AirGarde>>,
    /// Dimensions dont l'air gardé a changé depuis la dernière sauvegarde.
    airs_changes: std::collections::HashSet<String>,
    /// Dimensions où une bouteille vient d'être ouverte : leur air s'écrit sans attendre la minute.
    airs_presses: std::collections::HashSet<String>,
}

/// L'air gardé d'une case de pièce close.
#[derive(Clone, Copy, Debug)]
struct AirGarde {
    air: f32,
    /// L'air du lieu quand il a été noté.
    dehors: f32,
    /// Tic de jeu de la note.
    tic: i64,
    /// La note vient d'une nuit sautée : une zone qui la voit au même tic sait qu'un autre dormeur
    /// a déjà fait passer la nuit à la pièce. Une note de la respiration au même tic ne compte pas
    /// (revue de la passe 5).
    nuit: bool,
}

/// Au plus tant de cases d'air gardées, toutes dimensions : au-delà, les cases neuves ne sont pas
/// gardées, et le journal le dit une fois.
const MAX_AIRS_GARDES: usize = 262_144;

static ETAT: LazyLock<Mutex<Etat>> = LazyLock::new(|| Mutex::new(Etat::default()));

/// Le verrou, même empoisonné par une panique passée : les zones sont alors oubliées et relues.
fn etat() -> MutexGuard<'static, Etat> {
    ETAT.lock().unwrap_or_else(|e| {
        let mut g = e.into_inner();
        g.zones.clear();
        ETAT.clear_poison();
        g
    })
}

/// Lecteur des blocs du monde réel.
struct LecteurMonde<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl LecteurThermique for LecteurMonde<'_> {
    fn bloc(&self, pos: [i32; 3]) -> Option<Bloc> {
        let i = bloc_a(self.host, self.level, pos)?;
        let nom = crate::domaine::thermique::nom_de_table(&i.nom);
        Some(bloc_du_nom(nom, i.passable, i.allume, i.bougies))
    }
}

fn origine_pour(pieds: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|a| pieds[a].saturating_sub(DECALAGE[a]))
}

fn ecart(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3)
        .map(|k| a[k].saturating_sub(b[k]).saturating_abs())
        .max()
        .unwrap_or(0)
}

fn conditions_finies(c: &Conditions) -> bool {
    [c.t_dehors, c.t_sol, c.vent_kmh, c.soleil, c.ecart_ciel]
        .iter()
        .all(|v| v.is_finite())
}

/// Ce que la simulation rend au tick du joueur.
pub struct Lu {
    /// Température de la pièce close où se tient le joueur ; `None` hors d'une pièce.
    pub piece: Option<f32>,
}

/// Fait avancer d'une seconde la zone du joueur. `None` : rien n'a pu être calculé cette seconde
/// (joueur trop rapide, conditions illisibles) ; l'appelant garde alors l'air du dehors.
#[allow(clippy::too_many_arguments)]
pub fn seconde(
    host: &dyn Host,
    level: LevelRef,
    dimension: &str,
    uuid: u128,
    pieds: [i32; 3],
    tete: [i32; 3],
    ciel: bool,
    maintenant: &Conditions,
    moyennes: &Conditions,
) -> Option<Lu> {
    etat().mesures.appels += 1;
    if !conditions_finies(maintenant) || !conditions_finies(moyennes) {
        etat().mesures.non_finies += 1;
        return None;
    }
    let lecteur = LecteurMonde { host, level };
    let origine = origine_pour(pieds);
    // La zone est sortie de la table pendant le calcul : le verrou n'est pas tenu pendant les
    // lectures de blocs.
    let (ancienne, permis) = {
        let mut e = etat();
        let maintenant_i = Instant::now();
        e.zones
            .retain(|_, z| maintenant_i.duration_since(z.vu) < OUBLI);
        let permis = e
            .derniere_lecture
            .is_none_or(|t| maintenant_i.duration_since(t) >= ECART_LECTURES);
        (e.zones.remove(&uuid), permis)
    };
    let a_relire = match &ancienne {
        None => true,
        Some(z) => z.dimension != dimension || ecart(z.zone.origine(), origine) > RELIRE_APRES,
    };
    let debut = Instant::now();
    let mut zj = if a_relire {
        if !permis {
            let mut e = etat();
            e.mesures.sautees += 1;
            return None;
        }
        etat().derniere_lecture = Some(Instant::now());
        // 25 itérations à l'arrivée, le reste les secondes suivantes : plus de pic de tick à la
        // connexion, au portail ou en élytres (O5).
        let zone = Zone::lire_partiel(origine, DIMENSIONS, &lecteur, moyennes, ITERATIONS_ARRIVEE);
        let ms = debut.elapsed().as_secs_f32() * 1000.0;
        {
            let mut e = etat();
            e.mesures.lecture_ms = ms;
            e.mesures.lectures += 1;
        }
        ZoneJoueur {
            zone,
            dimension: dimension.to_string(),
            tranche: 0,
            attente_balayage: 0,
            conditions: None,
            tete,
            a_relire: Vec::new(),
            ici: None,
            ciel,
            t_dehors: maintenant.t_dehors,
            tendance: 0.0,
            historique: VecDeque::new(),
            volume_suivi: 0,
            air_pret: false,
            vu: Instant::now(),
        }
    } else {
        let mut zj = ancienne?;
        // Recentrer relit des milliers de blocs : il passe par le même budget que la lecture
        // complète (G-C3). Sans budget cette seconde, la zone attend la suivante.
        if ecart(zj.zone.origine(), origine) > RECENTRER_APRES && permis {
            etat().derniere_lecture = Some(Instant::now());
            let avant = zj.zone.origine();
            zj.zone.recentrer(origine, &lecteur, moyennes);
            // Recentrer ne relit que les colonnes nouvelles : les tranches changées juste avant
            // (une maison bâtie puis un pas) restent à relire, décalées dans la nouvelle zone.
            let dx = zj.zone.origine()[0] - avant[0];
            zj.a_relire = std::mem::take(&mut zj.a_relire)
                .into_iter()
                .filter_map(|t| usize::try_from(t as i32 - dx).ok())
                .filter(|&t| t < DIMENSIONS[0])
                .collect();
        } else if ecart(zj.zone.origine(), origine) > RECENTRER_APRES {
            etat().mesures.sautees += 1;
        } else if !zj.a_relire.is_empty() {
            // Une construction ou une explosion touche plusieurs tranches : jusqu'à
            // TRANCHES_PAR_SECONDE par seconde, dans l'ordre où elles ont changé.
            let n = zj.a_relire.len().min(TRANCHES_PAR_SECONDE);
            for x in zj.a_relire.drain(..n).collect::<Vec<_>>() {
                zj.zone.relire_tranche(x, &lecteur);
            }
        } else {
            // Les changements arrivent par `block_changed` : le balayage n'est plus qu'un filet de
            // sécurité, une tranche toutes les BALAYAGE_SECONDES secondes (O1).
            zj.attente_balayage += 1;
            if zj.attente_balayage >= BALAYAGE_SECONDES {
                zj.attente_balayage = 0;
                zj.zone.relire_tranche(zj.tranche, &lecteur);
                zj.tranche = (zj.tranche + 1) % DIMENSIONS[0];
            }
        }
        zj
    };
    if !zj.zone.a_converge() {
        zj.zone.equilibre_partiel(moyennes, ITERATIONS_PAR_SECONDE);
    }
    zj.zone.pas(maintenant, 1.0, Some(tete));
    crate::jeu::glace::noter(dimension, zj.zone.prendre_fonte());
    crate::jeu::glace::noter_gel(dimension, zj.zone.prendre_gel());
    zj.conditions = Some(*maintenant);
    zj.tete = tete;
    let air = zj.zone.air_a(tete).or_else(|| zj.zone.air_a(pieds));
    zj.ici = Some(match air {
        Some(a) => {
            noter_tendance(&mut zj, a.piece.then_some((a.t, a.volume)));
            Ici::Air(a)
        }
        None if lecteur.bloc(tete).and_then(|b| b.famille) == Some(Famille::Eau) => {
            noter_tendance(&mut zj, None);
            Ici::Eau
        }
        None => {
            noter_tendance(&mut zj, None);
            Ici::Bloc
        }
    });
    zj.ciel = ciel;
    zj.t_dehors = maintenant.t_dehors;
    zj.vu = Instant::now();
    let ms = debut.elapsed().as_secs_f32() * 1000.0;
    let piece = air
        .filter(|a| a.piece && a.t.is_finite())
        .map(|a| a.t.clamp(AIR_MIN, AIR_MAX));
    let mut e = etat();
    let m = &mut e.mesures;
    if !a_relire {
        m.seconde_ms = if m.seconde_ms == 0.0 {
            ms
        } else {
            0.9 * m.seconde_ms + 0.1 * ms
        };
    }
    e.zones.insert(uuid, zj);
    Some(Lu { piece })
}

/// Fenêtre de la tendance, en secondes de jeu.
const FENETRE_TENDANCE: usize = 60;

/// Note la température et le volume de la pièce de cette seconde (`None` hors d'une pièce close) et
/// en tire la tendance, en °C sur la dernière minute de jeu (sans saut d'échelle pendant la
/// première minute : l'écart cumulé rejoint continûment l'écart par minute à 60 s, FR-m1).
/// Une autre pièce (autre volume) repart d'un historique vide.
fn noter_tendance(zj: &mut ZoneJoueur, piece: Option<(f32, u32)>) {
    match piece.filter(|(t, _)| t.is_finite()) {
        Some((t, volume)) => {
            if volume != zj.volume_suivi {
                zj.historique.clear();
                zj.volume_suivi = volume;
            }
            if zj.historique.len() > FENETRE_TENDANCE {
                zj.historique.pop_front();
            }
            zj.historique.push_back(t);
        }
        None => {
            zj.historique.clear();
            zj.volume_suivi = 0;
        }
    }
    zj.tendance = match (zj.historique.front(), zj.historique.back()) {
        (Some(premier), Some(dernier)) => dernier - premier,
        _ => 0.0,
    };
}

/// Itérations de l'équilibre à l'arrivée dans une zone, puis à chaque seconde jusqu'à convergence.
const ITERATIONS_ARRIVEE: u32 = 25;
const ITERATIONS_PAR_SECONDE: u32 = 10;

/// La nuit a sauté (`sleep_finished_time`) : la pièce du dormeur passe la nuit, minute par minute
/// (O8 d ; lot C, revue F5). `secondes` : secondes de jeu sautées ; `restes` : les foyers suivis
/// et les secondes de feu qui leur restent ; `tic` : le tic de jeu.
pub fn nuit(uuid: u128, secondes: f32, restes: &[([i32; 3], f32)], tic: i64) {
    let air_actif = crate::jeu::etat::reglages().modules.air;
    // La zone sort de l'état le temps du calcul : le verrou n'est pas tenu pendant la nuit, minute
    // par minute (P3-m4). Les pièces qu'un autre dormeur a déjà fait passer la nuit sont notées.
    let (mut z, c, deja) = {
        let mut e = etat();
        let Some(c) = e.zones.get(&uuid).and_then(|z| z.conditions) else { return };
        let Some(z) = e.zones.remove(&uuid) else { return };
        let deja = if air_actif && z.air_pret {
            e.airs.get(&z.dimension).map(|gardes| pieces_deja_passees(&z.zone.cases_closes(), gardes, tic)).unwrap_or_default()
        } else {
            Vec::new()
        };
        (z, c, deja)
    };
    let tete = z.tete;
    let secondes = if secondes.is_finite() { secondes.clamp(0.0, 24_000.0 / 20.0) } else { 0.0 };
    let air = air_actif && z.air_pret;
    z.zone.nuit(&c, secondes, Some(tete), air, restes);
    // Au réveil, la pièce n'a plus la température d'hier soir : la tendance repart de zéro.
    noter_tendance(&mut z, None);
    // Une pièce déjà passée par un autre dormeur garde l'air qu'il lui a laissé : elle ne passe pas
    // la nuit deux fois, et les autres pièces de la zone la passent quand même (P5-C-m3).
    for &(k, a) in &deja {
        z.zone.fixer_air_piece(k, a);
    }
    let fonte = z.zone.prendre_fonte();
    let gel = z.zone.prendre_gel();
    let dimension = z.dimension.clone();
    {
        let mut e = etat();
        let Etat { zones, airs, airs_changes, .. } = &mut *e;
        if air {
            garder_air(&z, airs, airs_changes, tic, true);
        }
        zones.entry(uuid).or_insert(z);
    }
    crate::jeu::glace::noter(&dimension, fonte);
    crate::jeu::glace::noter_gel(&dimension, gel);
}

/// Les pièces closes de la zone (`cases` : pièce et case d'air) qu'un autre dormeur a déjà fait
/// passer la nuit à ce tic, avec l'air qu'il leur a laissé : une fois chacune.
fn pieces_deja_passees(cases: &[(u32, [i32; 3])], gardes: &HashMap<[i32; 3], AirGarde>, tic: i64) -> Vec<(u32, f32)> {
    let mut deja: Vec<(u32, f32)> = Vec::new();
    for (k, pos) in cases {
        if let Some(g) = gardes.get(pos).filter(|g| g.nuit && g.tic == tic)
            && !deja.iter().any(|(j, _)| j == k)
        {
            deja.push((*k, g.air));
        }
    }
    deja
}

/// Les sources qui rayonnent vers `centre`, lues dans la zone du joueur sans relire le monde (O3).
/// `None` sans zone, ou si la boîte de recherche sort de la zone : l'appelant lit alors le monde.
pub fn sources_vues(
    uuid: u128,
    dimension: &str,
    centre: [i32; 3],
    t_amb: f32,
) -> Option<(Vec<crate::domaine::climat::SourceVue>, bool)> {
    let e = etat();
    let z = e.zones.get(&uuid).filter(|z| z.dimension == dimension)?;
    z.zone.sources_vues(centre, t_amb)
}

/// Tranches changées relues au plus par seconde (475 blocs chacune).
const TRANCHES_PAR_SECONDE: usize = 3;

/// Secondes entre deux tranches du balayage de sécurité.
const BALAYAGE_SECONDES: u32 = 5;

/// Ce que `lire` rend en `pos` dans les zones suivies de cette dimension, borné à la plage de l'air.
/// Plusieurs zones peuvent voir la même position : celle dont le centre est le plus proche de `pos`
/// répond, puis la plus petite origine, pour que la réponse ne dépende pas de l'ordre de la table.
fn lire_zones(dimension: &str, pos: [i32; 3], lire: impl Fn(&Zone) -> Option<f32>) -> Option<f32> {
    let e = etat();
    e.zones
        .iter()
        .filter(|(_, z)| z.dimension == dimension)
        .filter_map(|(&uuid, z)| {
            let t = lire(&z.zone).filter(|t| t.is_finite())?;
            let o = z.zone.origine();
            let centre = [0, 1, 2].map(|a| o[a].saturating_add(DECALAGE[a]));
            Some((ecart(centre, pos), o, uuid, t))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)))
        .map(|(_, _, _, t)| t.clamp(AIR_MIN, AIR_MAX))
}

/// L'air d'une pièce close déjà simulée autour d'un joueur, s'il y en a une en `pos` : une serre
/// ou une étable proche d'un joueur prend sa vraie température (O9). `None` dehors, dans un bloc
/// plein ou hors zone.
pub fn piece_suivie(dimension: &str, pos: [i32; 3]) -> Option<f32> {
    lire_zones(dimension, pos, |z| {
        z.air_a(pos).filter(|a| a.piece).map(|a| a.t)
    })
}

/// La température de ce que garde un coffre ou un tonneau en `pos` : la même règle que
/// `piece_suivie`, mais un rangement plein prend l'air de la pièce close contre lui
/// (`Zone::air_contre`). `None` s'il ne touche aucune pièce close suivie.
pub fn rangement_suivi(dimension: &str, pos: [i32; 3]) -> Option<f32> {
    lire_zones(dimension, pos, |z| z.air_contre(pos))
}

// ---------------------------------------------------------------- qualité de l'air (lot C)

/// Ce que la zone d'un joueur dit de son air, toutes les 10 s, pour que le jeu y regarde.
pub struct ReleveAir {
    /// Boîte de la zone, pour chercher les occupants.
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Plantes qui touchent une pièce close : le jeu dit lesquelles sont éclairées.
    pub plantes: Vec<[i32; 3]>,
    /// Feux à éteindre : ils touchent une pièce close dont l'air est sous 30 %.
    pub etouffes: Vec<[i32; 3]>,
}

/// Note dans la table partagée l'air des pièces closes de la zone ; les cases dont l'air est celui
/// du lieu n'y restent pas.
fn garder_air(
    z: &ZoneJoueur,
    airs: &mut HashMap<String, HashMap<[i32; 3], AirGarde>>,
    changes: &mut std::collections::HashSet<String>,
    tic: i64,
    nuit: bool,
) {
    let dehors = z.zone.air_a(z.tete).filter(|a| !a.close).map(|a| a.qualite);
    let total: usize = airs.values().map(HashMap::len).sum();
    let gardes = airs.entry(z.dimension.clone()).or_default();
    let mut plein = false;
    let mut place = MAX_AIRS_GARDES.saturating_sub(total);
    for (k, pos) in z.zone.cases_closes() {
        let Some(air) = z.zone.air_piece(k) else { continue };
        let lieu = dehors.unwrap_or(air_du_lieu_de(&z.zone));
        if (air - lieu).abs() < 0.5 {
            gardes.remove(&pos);
            continue;
        }
        let neuve = !gardes.contains_key(&pos);
        if neuve && place == 0 {
            plein = true;
            continue;
        }
        if neuve {
            place -= 1;
        }
        gardes.insert(pos, AirGarde { air, dehors: lieu, tic, nuit });
    }
    changes.insert(z.dimension.clone());
    if plein {
        crate::jeu::serveur::journal_une_fois(
            "airs pleins",
            &format!("plus de {MAX_AIRS_GARDES} cases d'air gardées : les pièces neuves repartent de l'air du lieu"),
        );
    }
}

/// L'air du lieu que la zone connaît (celui de ses volumes ouverts).
fn air_du_lieu_de(zone: &Zone) -> f32 {
    zone.air_dehors()
}

/// Une seconde d'air pour la zone du joueur : l'air du dehors vaut `dehors` (air du lieu), les
/// pièces closes suivent leur bilan. Une zone neuve reprend l'air gardé des pièces qu'elle voit ;
/// une pièce qu'une autre zone a déjà fait avancer à ce tic en prend l'air sans avancer une
/// deuxième fois. Rend l'air à la tête (ou aux pieds) ; `None` sans zone dans cette dimension
/// (modèle simple, habitat coupé, zone pas encore lue).
pub fn seconde_d_air(
    uuid: u128,
    dimension: &str,
    tete: [i32; 3],
    pieds: [i32; 3],
    dehors: f32,
    tic: i64,
) -> Option<Air> {
    let mut e = etat();
    let Etat { zones, airs, airs_changes, .. } = &mut *e;
    let z = zones.get_mut(&uuid).filter(|z| z.dimension == dimension)?;
    z.zone.fixer_air_dehors(dehors);
    let cases = z.zone.cases_closes();
    let gardes = airs.entry(dimension.to_string()).or_default();
    if !z.air_pret {
        z.zone.initialiser_air(dehors);
        // Reprise : chaque pièce prend la moyenne de ses cases gardées, l'air du lieu ailleurs.
        let mut sommes: HashMap<u32, (f32, u32)> = HashMap::new();
        for (k, pos) in &cases {
            let s = sommes.entry(*k).or_insert((0.0, 0));
            s.0 += gardes.get(pos).map_or(dehors, |g| g.air);
            s.1 += 1;
        }
        for (k, (somme, n)) in sommes {
            z.zone.fixer_air_piece(k, somme / n.max(1) as f32);
        }
        z.air_pret = true;
    }
    let mut figees = Vec::new();
    for (k, pos) in &cases {
        if !figees.contains(k)
            && let Some(g) = gardes.get(pos).filter(|g| g.tic == tic)
        {
            z.zone.fixer_air_piece(*k, g.air);
            figees.push(*k);
        }
    }
    z.zone.pas_air_sauf(1.0 / 60.0, &figees);
    garder_air(z, airs, airs_changes, tic, false);
    z.zone.air_a(tete).or_else(|| z.zone.air_a(pieds))
}

/// Ce que le jeu doit regarder dans la zone du joueur (plantes, feux étouffés). Oublie au passage
/// l'air gardé des cases de la zone qui ne sont plus d'une pièce close (mur cassé, porte ouverte).
pub fn releve_air(uuid: u128, dimension: &str) -> Option<ReleveAir> {
    let mut e = etat();
    let Etat { zones, airs, .. } = &mut *e;
    let z = zones.get(&uuid).filter(|z| z.dimension == dimension && z.air_pret)?;
    if let Some(gardes) = airs.get_mut(dimension) {
        for pos in z.zone.cases_hors_pieces_closes() {
            gardes.remove(&pos);
        }
    }
    let o = z.zone.origine();
    Some(ReleveAir {
        min: [0, 1, 2].map(|a| o[a] as f64),
        max: [0, 1, 2].map(|a| o[a] as f64 + DIMENSIONS[a] as f64),
        plantes: z.zone.plantes_des_pieces(),
        etouffes: z.zone.feux_etouffes(),
    })
}

/// Les cheminées et poêles allumés de la zone du joueur, que le module air soit allumé ou non :
/// le jeu suit leur combustible (revue F2).
pub fn foyers_allumes(uuid: u128, dimension: &str) -> Vec<[i32; 3]> {
    let e = etat();
    e.zones
        .get(&uuid)
        .filter(|z| z.dimension == dimension)
        .map(|z| z.zone.foyers_allumes())
        .unwrap_or_default()
}

/// Les plantes autour de `centre`, lues dans la zone du joueur (revue F11) ; `None` si la boîte
/// sort de la zone : l'appelant lit alors le monde.
pub fn plantes_autour(uuid: u128, dimension: &str, centre: [i32; 3], rayon: i32) -> Option<u32> {
    let e = etat();
    let z = e.zones.get(&uuid).filter(|z| z.dimension == dimension)?;
    let coin = |s: i32| [0, 1, 2].map(|a| centre[a].saturating_add(s * rayon));
    z.zone.temperature(coin(-1))?;
    z.zone.temperature(coin(1))?;
    Some(z.zone.plantes_autour(centre, rayon))
}

/// Les plantes éclairées et les têtes qui respirent, vues par le jeu.
pub fn noter_air(uuid: u128, dimension: &str, eclairees: &[[i32; 3]], tetes: &[[i32; 3]]) {
    let mut e = etat();
    if let Some(z) = e.zones.get_mut(&uuid).filter(|z| z.dimension == dimension) {
        z.zone.noter_plantes(eclairees);
        z.zone.noter_occupants(tetes);
    }
}

/// L'air de la pièce close du joueur en `pos` et son volume ; `None` hors d'une pièce close.
pub fn piece_close(uuid: u128, dimension: &str, pos: [i32; 3]) -> Option<(f32, u32)> {
    let e = etat();
    let z = e.zones.get(&uuid).filter(|z| z.dimension == dimension && z.air_pret)?;
    z.zone.air_a(pos).filter(|a| a.close).map(|a| (a.qualite, a.volume))
}

/// Une bouteille d'air ouverte en `pos` : la pièce close y gagne `apport(volume)` points, dans
/// toutes les zones qui la voient (revue F3). Rend le volume de la pièce, `None` hors d'une pièce
/// close suivie.
pub fn ouvrir_bouteille(uuid: u128, dimension: &str, pos: [i32; 3], apport: impl Fn(u32) -> f32, tic: i64) -> Option<u32> {
    let mut e = etat();
    let Etat { zones, airs, airs_changes, airs_presses, .. } = &mut *e;
    let a = zones
        .get(&uuid)
        .filter(|z| z.dimension == dimension && z.air_pret)?
        .zone
        .air_a(pos)
        .filter(|a| a.close)?;
    let points = apport(a.volume);
    airs_presses.insert(dimension.to_string());
    for z in zones.values_mut().filter(|z| z.dimension == dimension && z.air_pret) {
        if z.zone.air_a(pos).is_some_and(|b| b.close) {
            z.zone.ajouter_air(pos, points);
            garder_air(z, airs, airs_changes, tic, false);
        }
    }
    Some(a.volume)
}

/// L'air d'une pièce close suivie en `pos` (étable) ; `None` dehors ou hors zone. L'air des
/// pièces est le même dans toutes les zones qui les voient.
pub fn air_suivi(dimension: &str, pos: [i32; 3]) -> Option<f32> {
    let e = etat();
    e.zones
        .values()
        .filter(|z| z.dimension == dimension && z.air_pret)
        .find_map(|z| z.zone.air_a(pos).filter(|a| a.close && a.qualite.is_finite()))
        .map(|a| a.qualite)
}

/// L'air de la pièce close où dort le joueur, lu dans sa propre zone, celle qui a passé la nuit
/// (revue S3).
pub fn air_du_dormeur(uuid: u128, dimension: &str, tete: [i32; 3], pieds: [i32; 3]) -> Option<f32> {
    let e = etat();
    let z = e.zones.get(&uuid).filter(|z| z.dimension == dimension && z.air_pret)?;
    [tete, pieds]
        .iter()
        .find_map(|p| z.zone.air_a(*p).filter(|a| a.close && a.qualite.is_finite()))
        .map(|a| a.qualite)
}

/// Le foyer en `pos` a-t-il un conduit vers le ciel ? `None` hors de toute zone suivie.
pub fn conduit(dimension: &str, pos: [i32; 3]) -> Option<bool> {
    let e = etat();
    e.zones
        .values()
        .filter(|z| z.dimension == dimension)
        .find_map(|z| z.zone.conduit(pos))
}

/// La pièce que chauffe le foyer en `pos` : `None` hors de toute zone suivie ; `Some(None)` s'il
/// ne touche aucune pièce close ; sinon son volume (revue E11).
pub fn piece_chauffee(dimension: &str, pos: [i32; 3]) -> Option<Option<u32>> {
    let e = etat();
    e.zones
        .values()
        .filter(|z| z.dimension == dimension && z.zone.temperature(pos).is_some())
        .map(|z| z.zone.piece_chauffee(pos))
        .next()
}

/// Dimensions dont l'air gardé a été relu de la sauvegarde.
static AIRS_RELUS: LazyLock<Mutex<std::collections::HashSet<LevelRef>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

/// Dimensions dont l'air gardé vient d'une version plus récente du mod : il n'est jamais réécrit
/// (P5-C-M1) ; les pièces y repartent de l'air du lieu.
static AIRS_FIGES: LazyLock<Mutex<std::collections::HashSet<LevelRef>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

/// Au tic du niveau `ici` : l'air gardé des pièces closes est relu une fois de la pièce jointe du
/// niveau, puis écrit chaque minute s'il a changé (revue F4 : une base de l'End garde son air après
/// une reconnexion ou un redémarrage).
pub fn garder_les_airs(host: &mut dyn ServerHost, ici: LevelRef) {
    let Some(t) = ici.game_time(host) else { return };
    if t % 20 != 0 || !crate::jeu::etat::reglages().modules.air {
        return;
    }
    let relu = crate::jeu::etat::verrou(&AIRS_RELUS).contains(&ici);
    let Some(dimension) = dimension_de(host, ici) else { return };
    if !relu {
        // Une lecture qui échoue n'est pas un air vide : elle est retentée à la seconde suivante,
        // et rien n'est écrit d'ici là (P5-C-M1).
        let gardes = match crate::jeu::etat::AIR_DES_PIECES.get(host.attachments(), mod_api::Holder::Level) {
            Ok(g) => g,
            Err(e) => {
                crate::jeu::serveur::journal_une_fois(
                    "air des pièces illisible",
                    &format!("la pièce jointe de l'air des pièces ne se lit pas ({e:?}) : on réessaie"),
                );
                return;
            }
        };
        crate::jeu::etat::verrou(&AIRS_RELUS).insert(ici);
        if gardes.inconnu.is_some() {
            crate::jeu::etat::verrou(&AIRS_FIGES).insert(ici);
            crate::jeu::serveur::journal_une_fois(
                "air des pièces récent",
                "air des pièces d'une version plus récente du mod : il n'est pas réécrit",
            );
            return;
        }
        if !gardes.cases.is_empty() {
            charger_airs(&dimension, &gardes.cases);
        }
        return;
    }
    // Une bouteille ouverte s'écrit à la seconde suivante : sans cela, quitter le monde moins d'une
    // minute après la perdait (essai en jeu du 15/12/2026). Le reste de l'air attend la minute.
    let presse = etat().airs_presses.remove(&dimension);
    if (t % 1200 != 0 && !presse) || crate::jeu::etat::verrou(&AIRS_FIGES).contains(&ici) {
        return;
    }
    if let Some(cases) = airs_a_sauver(&dimension) {
        let _ = crate::jeu::etat::AIR_DES_PIECES.set(
            host.attachments(),
            mod_api::Holder::Level,
            crate::jeu::etat::AirDesPieces { cases, inconnu: None },
        );
    }
}

/// Le nom de la dimension du niveau `ici`, parmi celles que les zones connaissent et celles du jeu.
pub(crate) fn dimension_de(host: &dyn Host, ici: LevelRef) -> Option<String> {
    let mut noms: Vec<String> = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"].map(String::from).to_vec();
    noms.extend(etat().zones.values().map(|z| z.dimension.clone()));
    noms.into_iter().find(|d| host.level(d) == Some(ici))
}

/// L'air gardé d'une dimension à écrire dans la sauvegarde, s'il a changé depuis la dernière fois.
pub fn airs_a_sauver(dimension: &str) -> Option<Vec<([i32; 3], f32, f32)>> {
    let mut e = etat();
    if !e.airs_changes.remove(dimension) {
        return None;
    }
    let mut v: Vec<([i32; 3], f32, f32)> = e
        .airs
        .get(dimension)
        .map(|m| m.iter().map(|(p, g)| (*p, g.air, g.dehors)).collect())
        .unwrap_or_default();
    v.sort_by_key(|(p, _, _)| *p);
    v.truncate(crate::jeu::etat::MAX_CASES_D_AIR);
    Some(v)
}

/// L'air gardé d'une dimension, relu de la sauvegarde : les zones de cette dimension le reprennent.
pub fn charger_airs(dimension: &str, cases: &[([i32; 3], f32, f32)]) {
    let mut e = etat();
    let Etat { zones, airs, .. } = &mut *e;
    let gardes = airs.entry(dimension.to_string()).or_default();
    for (pos, air, dehors) in cases {
        gardes.entry(*pos).or_insert(AirGarde { air: *air, dehors: *dehors, tic: i64::MIN, nuit: false });
    }
    for z in zones.values_mut().filter(|z| z.dimension == dimension) {
        z.air_pret = false;
    }
}

/// Aucune zone suivie : `block_changed`, appelé à chaque bloc changé du monde, s'arrête là.
pub fn aucune_zone() -> bool {
    etat().zones.is_empty()
}

/// Un bloc a changé à `pos` (cassé, posé, poussé, explosé, commande) : les zones qui le contiennent
/// relisent ses tranches à leurs prochaines secondes, au lieu d'attendre leur tour. Les zones d'une
/// autre `dimension` (si on la connaît) ne sont pas touchées (G-C10).
pub fn bloc_change(dimension: Option<&str>, pos: [i32; 3]) {
    let mut e = etat();
    let mut signales = 0;
    for z in e.zones.values_mut() {
        if dimension.is_some_and(|d| d != z.dimension) {
            continue;
        }
        let o = z.zone.origine();
        let dans = (0..3).all(|a| {
            let d = pos[a].saturating_sub(o[a]);
            (-1..=DIMENSIONS[a] as i32).contains(&d)
        });
        if !dans {
            continue;
        }
        let x = pos[0].saturating_sub(o[0]);
        signales += 1;
        for t in [x - 1, x, x + 1] {
            if (0..DIMENSIONS[0] as i32).contains(&t) && !z.a_relire.contains(&(t as usize)) {
                z.a_relire.push(t as usize);
            }
        }
    }
    e.mesures.blocs_signales += signales;
}

/// Compte accordé dans les deux langues : `0` prend le singulier en français et le pluriel en
/// anglais (F-M3 / E-M1).
fn compte_texte(n: u32, cle_0: &str, cle_1: &str, cle_n: &str) -> mod_api::Text {
    let cle = match n {
        0 => cle_0,
        1 => cle_1,
        _ => cle_n,
    };
    crate::jeu::eau::message(cle, vec![mod_api::Text::literal(n.to_string())])
}

/// Ce que montre `/survie chaleur` à un joueur ; l'opérateur voit en plus ce que coûte la
/// simulation. Traduit côté client.
pub fn resume(uuid: u128, operateur: bool) -> Option<Vec<mod_api::Text>> {
    use crate::jeu::eau::message;
    use crate::jeu::format::nombre_texte;
    use mod_api::Text;

    let e = etat();
    let z = e.zones.get(&uuid)?;
    let dehors = nombre_texte(z.t_dehors, 0);
    let mut lignes = Vec::new();
    match z.ici? {
        Ici::Air(a) if a.piece => {
            lignes.push(message(
                "cmd_chaleur_piece_close",
                vec![
                    compte_texte(a.volume, "cmd_chaleur_bloc_air_0", "cmd_chaleur_bloc_air_1", "cmd_chaleur_bloc_air_n"),
                    nombre_texte(a.t.clamp(AIR_MIN, AIR_MAX), 0),
                    dehors,
                ],
            ));
            let sens = if z.tendance.is_finite() && z.tendance > 0.05 {
                message("cmd_chaleur_rechauffe", vec![nombre_texte(z.tendance, 1)])
            } else if z.tendance.is_finite() && z.tendance < -0.05 {
                message("cmd_chaleur_refroidit", vec![nombre_texte(z.tendance, 1)])
            } else {
                message("cmd_chaleur_equilibre", vec![])
            };
            lignes.push(sens);
            let mut recu = Vec::new();
            if a.puissance > 0.5 {
                recu.push(message("cmd_chaleur_feux", vec![nombre_texte(a.puissance, 0)]));
            } else if a.puissance < -0.5 {
                recu.push(message("cmd_chaleur_froid_ame", vec![nombre_texte(a.puissance, 0)]));
            }
            if a.vitrage {
                recu.push(message("cmd_chaleur_soleil", vec![]));
            }
            recu.push(message("cmd_chaleur_corps", vec![]));
            lignes.push(message("cmd_chaleur_recue", vec![crate::jeu::format::joindre(recu, ", ")]));
        }
        Ici::Air(_) if z.ciel => lignes.push(message("cmd_chaleur_dehors", vec![dehors])),
        Ici::Air(_) => {
            lignes.push(message("cmd_chaleur_ouverte", vec![dehors]));
            lignes.push(message("cmd_chaleur_indice", vec![]));
        }
        Ici::Eau => lignes.push(message("cmd_chaleur_eau", vec![])),
        Ici::Bloc => lignes.push(message("cmd_chaleur_bloc", vec![])),
    }
    // Le rappel des délais ne sert qu'à qui construit : une phrase courte, dans une pièce (G-E9).
    if matches!(z.ici, Some(Ici::Air(a)) if a.piece) {
        lignes.push(message("cmd_chaleur_delai", vec![]));
    }
    if operateur {
        let m = e.mesures;
        lignes.push(message(
            "cmd_chaleur_op_zone",
            vec![
                Text::literal(DIMENSIONS[0].to_string()),
                Text::literal(DIMENSIONS[1].to_string()),
                Text::literal(DIMENSIONS[2].to_string()),
                compte_texte(
                    z.zone.nombre_de_pieces() as u32,
                    "cmd_chaleur_op_piece_0",
                    "cmd_chaleur_op_piece_1",
                    "cmd_chaleur_op_piece_n",
                ),
                compte_texte(
                    e.zones.len() as u32,
                    "cmd_chaleur_op_joueur_0",
                    "cmd_chaleur_op_joueur_1",
                    "cmd_chaleur_op_joueur_n",
                ),
            ],
        ));
        lignes.push(message(
            "cmd_chaleur_op_cout",
            vec![
                nombre_texte(m.lecture_ms, 1),
                nombre_texte(m.seconde_ms, 2),
                compte_texte(
                    m.sautees.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_sautee_0",
                    "cmd_chaleur_op_sautee_1",
                    "cmd_chaleur_op_sautee_n",
                ),
            ],
        ));
        lignes.push(message(
            "cmd_chaleur_op_suivi",
            vec![
                Text::literal(format!("{:?}", z.zone.origine())),
                compte_texte(
                    z.a_relire.len() as u32,
                    "cmd_chaleur_op_tranche_0",
                    "cmd_chaleur_op_tranche_1",
                    "cmd_chaleur_op_tranche_n",
                ),
                message(if z.zone.a_converge() { "cmd_chaleur_op_eq_oui" } else { "cmd_chaleur_op_eq_non" }, vec![]),
                compte_texte(
                    m.lectures.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_lecture_0",
                    "cmd_chaleur_op_lecture_1",
                    "cmd_chaleur_op_lecture_n",
                ),
                compte_texte(
                    m.blocs_signales.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_bloc_0",
                    "cmd_chaleur_op_bloc_1",
                    "cmd_chaleur_op_bloc_n",
                ),
            ],
        ));
        lignes.push(message(
            "cmd_chaleur_op_simulees",
            vec![Text::literal(m.appels.to_string()), Text::literal(m.non_finies.to_string())],
        ));
        let n = crate::jeu::glace::comptes();
        lignes.push(message(
            "cmd_chaleur_op_glace",
            vec![
                compte_texte(
                    n.fondus.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_fondu_0",
                    "cmd_chaleur_op_fondu_1",
                    "cmd_chaleur_op_fondu_n",
                ),
                compte_texte(
                    n.geles.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_gele_0",
                    "cmd_chaleur_op_gele_1",
                    "cmd_chaleur_op_gele_n",
                ),
                compte_texte(
                    n.perdues.min(u32::MAX as u64) as u32,
                    "cmd_chaleur_op_perdu_0",
                    "cmd_chaleur_op_perdu_1",
                    "cmd_chaleur_op_perdu_n",
                ),
            ],
        ));
    }
    Some(lignes)
}

/// Oublie la zone d'un joueur (parti, spectateur, modèle thermique coupé).
pub fn oublier(uuid: u128) {
    etat().zones.remove(&uuid);
}

/// Le serveur s'arrête : les zones suivies décrivaient ce monde-là (G-F3).
pub fn oublier_le_monde() {
    *etat() = Etat::default();
    crate::jeu::etat::verrou(&AIRS_RELUS).clear();
    crate::jeu::etat::verrou(&AIRS_FIGES).clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::thermique::{Bloc, Conditions};

    #[test]
    fn seules_les_pieces_deja_passees_a_ce_tic_gardent_leur_air() {
        // P5-C-m3 : deux pièces closes ; la première a passé la nuit chez un autre dormeur.
        let cases = [(1, [0, 64, 0]), (1, [1, 64, 0]), (2, [5, 64, 0])];
        let mut gardes = HashMap::new();
        gardes.insert([0, 64, 0], AirGarde { air: 40.0, dehors: 100.0, tic: 500, nuit: true });
        gardes.insert([1, 64, 0], AirGarde { air: 40.0, dehors: 100.0, tic: 500, nuit: true });
        gardes.insert([5, 64, 0], AirGarde { air: 70.0, dehors: 100.0, tic: 300, nuit: true });
        assert_eq!(pieces_deja_passees(&cases, &gardes, 500), vec![(1, 40.0)]);
        assert!(pieces_deja_passees(&cases, &gardes, 501).is_empty());
        // Revue de la passe 5 : la respiration du dormeur au même tic n'est pas une nuit passée.
        gardes.insert([5, 64, 0], AirGarde { air: 70.0, dehors: 100.0, tic: 500, nuit: false });
        assert_eq!(pieces_deja_passees(&cases, &gardes, 500), vec![(1, 40.0)]);
        gardes.insert([0, 64, 0], AirGarde { air: 40.0, dehors: 100.0, tic: 500, nuit: false });
        gardes.insert([1, 64, 0], AirGarde { air: 40.0, dehors: 100.0, tic: 500, nuit: false });
        assert!(pieces_deja_passees(&cases, &gardes, 500).is_empty());
    }

    struct Monde<F: Fn([i32; 3]) -> Bloc>(F);
    impl<F: Fn([i32; 3]) -> Bloc> LecteurThermique for Monde<F> {
        fn bloc(&self, pos: [i32; 3]) -> Option<Bloc> {
            Some((self.0)(pos))
        }
    }

    /// Une cabane de pierre close (intérieur 3 × 2 × 3) au centre de la zone d'un joueur placé en
    /// (0, 64, 0), avec un feu de camp allumé.
    fn cabane(p: [i32; 3]) -> Bloc {
        let [x, y, z] = p;
        let dedans = (-1..=1).contains(&x) && (64..=65).contains(&y) && (-1..=1).contains(&z);
        let mur = (-2..=2).contains(&x) && (63..=66).contains(&y) && (-2..=2).contains(&z);
        if p == [1, 64, 1] {
            bloc_du_nom("campfire", false, true, 0)
        } else if dedans || !mur {
            Bloc::AIR
        } else {
            bloc_du_nom("stone", false, false, 0)
        }
    }

    fn zone_de(uuid: u128) -> ZoneJoueur {
        let c = Conditions::calmes(10.0, 10.0);
        let zone = Zone::lire([-12, 58, -12], DIMENSIONS, &Monde(cabane), &c);
        ZoneJoueur {
            zone,
            dimension: format!("essai:{uuid}"),
            tranche: 0,
            attente_balayage: 0,
            conditions: Some(c),
            tete: [0, 65, 0],
            a_relire: Vec::new(),
            ici: None,
            ciel: false,
            t_dehors: 10.0,
            tendance: 0.0,
            historique: VecDeque::new(),
            volume_suivi: 0,
            air_pret: false,
            vu: Instant::now(),
        }
    }

    /// Revue « frigo » : un saut de 2 °C à l'entrée se lit +2 °C sur la minute, pas +12 °C par
    /// minute ; une pièce qui monte de 0,05 °C par seconde se lit +3 °C ; hors d'une pièce, rien.
    #[test]
    fn la_tendance_est_l_ecart_de_la_derniere_minute() {
        let mut zj = zone_de(0xC3);
        noter_tendance(&mut zj, Some((-6.0, 8)));
        noter_tendance(&mut zj, Some((-4.0, 8)));
        assert!((zj.tendance - 2.0).abs() < 1e-4, "{}", zj.tendance);
        for _ in 0..70 {
            noter_tendance(&mut zj, Some((-4.0, 8)));
        }
        assert_eq!(zj.tendance, 0.0);
        for k in 1..=80 {
            noter_tendance(&mut zj, Some((-4.0 + 0.05 * k as f32, 8)));
        }
        assert!((zj.tendance - 3.0).abs() < 1e-3, "{}", zj.tendance);
        noter_tendance(&mut zj, None);
        assert_eq!(zj.tendance, 0.0);
        assert!(zj.historique.is_empty());
        // Un palier après un saut initial ne saute pas du simple au double à 30 s (FR-m1).
        noter_tendance(&mut zj, Some((10.0, 8)));
        noter_tendance(&mut zj, Some((10.7, 8)));
        for _ in 2..=35 {
            noter_tendance(&mut zj, Some((10.7, 8)));
            assert!((zj.tendance - 0.7).abs() < 1e-4, "saut artificiel : {}", zj.tendance);
        }
    }

    /// Passer d'une pièce à une autre (un autre volume) ne mêle pas leurs températures.
    #[test]
    fn la_tendance_repart_dans_une_autre_piece() {
        let mut zj = zone_de(0xC4);
        for _ in 0..30 {
            noter_tendance(&mut zj, Some((-6.0, 8)));
        }
        noter_tendance(&mut zj, Some((18.0, 75)));
        assert_eq!(zj.tendance, 0.0, "la cuisine n'hérite pas du frigo");
        assert_eq!(zj.historique.len(), 1);
        noter_tendance(&mut zj, Some((18.5, 75)));
        assert!((zj.tendance - 0.5).abs() < 1e-4, "{}", zj.tendance);
    }

    /// Les températures suivies : la zone la plus proche répond, un coffre plein lit l'air de la
    /// pièce contre lui, un bloc qui ne touche aucune pièce ne dit rien.
    #[test]
    fn les_temperatures_suivies_viennent_de_la_zone_la_plus_proche() {
        let dim = "essai:rangement";
        // La même cabane vue par deux zones, l'une chauffée à 10 °C dehors, l'autre à 30 °C, et
        // un coffre dans le mur est de la cabane.
        let avec_coffre = |p: [i32; 3]| {
            if p == [2, 64, 0] {
                bloc_du_nom("chest", false, false, 0)
            } else {
                cabane(p)
            }
        };
        let proche = Zone::lire(
            [-12, 58, -12],
            DIMENSIONS,
            &Monde(avec_coffre),
            &Conditions::calmes(10.0, 10.0),
        );
        let loin = Zone::lire(
            [-15, 58, -12],
            DIMENSIONS,
            &Monde(avec_coffre),
            &Conditions::calmes(30.0, 30.0),
        );
        let t_proche = proche.air_a([0, 65, 0]).unwrap().t;
        let t_loin = loin.air_a([0, 65, 0]).unwrap().t;
        assert!((t_proche - t_loin).abs() > 5.0);
        {
            let mut e = etat();
            for (u, zone) in [(0xD1u128, loin), (0xD2, proche)] {
                let mut z = zone_de(u);
                z.zone = zone;
                z.dimension = dim.to_string();
                e.zones.insert(u, z);
            }
        }
        for _ in 0..3 {
            assert_eq!(piece_suivie(dim, [0, 65, 0]), Some(t_proche));
            assert_eq!(rangement_suivi(dim, [0, 65, 0]), Some(t_proche));
            assert_eq!(rangement_suivi(dim, [2, 64, 0]), Some(t_proche));
        }
        assert_eq!(
            piece_suivie(dim, [2, 64, 0]),
            None,
            "le coffre n'est pas de l'air"
        );
        assert_eq!(
            rangement_suivi(dim, [-2, 63, -2]),
            None,
            "un coin de mur ne touche pas la pièce"
        );
        assert_eq!(rangement_suivi("essai:ailleurs", [2, 64, 0]), None);
        let mut e = etat();
        e.zones.remove(&0xD1);
        e.zones.remove(&0xD2);
    }

    /// Deux joueurs dans la même pièce respirent le même air, une zone retirée garde le sien et
    /// la zone qui la remplace le reprend (revues F3, F4, S2).
    #[test]
    fn l_air_d_une_piece_est_partage_et_garde() {
        let dim = "essai:partage";
        let (a, b) = (0xA1, 0xB2);
        {
            let mut e = etat();
            for u in [a, b] {
                let mut z = zone_de(u);
                z.dimension = dim.to_string();
                e.zones.insert(u, z);
            }
        }
        let tete = [0, 65, 0];
        let pieds = [0, 64, 0];
        let mut air = (100.0, 100.0);
        for tic in 0..120 {
            let x = seconde_d_air(a, dim, tete, pieds, 100.0, tic * 20).unwrap();
            let y = seconde_d_air(b, dim, tete, pieds, 100.0, tic * 20).unwrap();
            assert!(x.close && y.close);
            air = (x.qualite, y.qualite);
        }
        // Même air pour les deux, et la pièce n'a avancé qu'une fois par seconde : un feu de camp
        // dans 17 blocs d'air fait -35 %/min ; en 2 min, la pièce passe sous 30 % et y plafonne.
        assert_eq!(air.0, air.1);
        assert!(air.0 < 40.0 && air.0 > 20.0, "{air:?}");
        // Le joueur A part, revient : sa zone neuve reprend l'air gardé.
        etat().zones.remove(&a);
        let mut z = zone_de(a);
        z.dimension = dim.to_string();
        etat().zones.insert(a, z);
        let x = seconde_d_air(a, dim, tete, pieds, 100.0, 10_000).unwrap();
        assert!((x.qualite - air.0).abs() < 2.0, "{} {}", x.qualite, air.0);
        // La sauvegarde rend ce qui a été gardé.
        let sauve = airs_a_sauver(dim).unwrap();
        assert!(!sauve.is_empty());
        assert!(airs_a_sauver(dim).is_none());
        // Une bouteille ouverte demande une écriture sans attendre la minute, et la pièce a changé.
        let avant = x.qualite;
        assert_eq!(ouvrir_bouteille(a, dim, tete, |v| 1000.0 / v as f32, 10_020), Some(17));
        assert!(etat().airs_presses.remove(dim));
        assert!(airs_a_sauver(dim).is_some());
        let apres = seconde_d_air(a, dim, tete, pieds, 100.0, 10_040).unwrap().qualite;
        assert!(apres > avant + 50.0, "{avant} {apres}");
        for u in [a, b] {
            oublier(u);
        }
        etat().airs.remove(dim);
    }

    #[test]
    fn resume_chaleur_se_rend_en_francais_et_en_anglais_avec_accords() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let u = 0xE55A_1001_u128;
        let mut zj = zone_de(u);
        zj.ici = Some(Ici::Air(Air {
            t: 19.0,
            piece: true,
            volume: 17,
            puissance: 1200.0,
            vitrage: true,
            close: true,
            qualite: 100.0,
        }));
        zj.tendance = 0.4;
        etat().zones.insert(u, zj);
        let lignes = resume(u, true).expect("résumé présent");
        oublier(u);

        let fr_txt: Vec<String> = lignes.iter().map(|t| rendre(t, &fr)).collect();
        let en_txt: Vec<String> = lignes.iter().map(|t| rendre(t, &en)).collect();
        assert!(fr_txt[0].contains("pièce close de 17 blocs d'air"), "{fr_txt:?}");
        assert!(en_txt[0].contains("closed room of 17 air blocks"), "{en_txt:?}");
        assert!(fr_txt[1].contains("+0,4\u{a0}°C"), "{fr_txt:?}");
        assert!(en_txt[1].contains("+0.4\u{a0}°C"), "{en_txt:?}");
        // En anglais : 0 prend le pluriel dans les lignes opérateur (E-M1 / F-M3), et aucune virgule décimale.
        assert!(en_txt.iter().any(|l| l.starts_with("Operator:")), "{en_txt:?}");
        assert!(en_txt.iter().any(|l| l.contains("0 slices to rescan")), "{en_txt:?}");
        for l in &en_txt {
            assert!(!l.contains("message.realistic_survival"), "{l}");
            let chars: Vec<char> = l.chars().collect();
            assert!(!chars.windows(3).any(|w| w[0].is_ascii_digit() && w[1] == ',' && w[2].is_ascii_digit()), "{l}");
        }
    }
}
