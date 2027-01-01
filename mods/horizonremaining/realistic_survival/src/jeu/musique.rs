//! Adaptateur Horizon pour la musique d'ambiance (lot « musique »).
//!
//! - **Serveur** : suit les événements que seul le serveur voit de façon fiable (coups reçus/donnés,
//!   monstres hostiles à portée qui visent le joueur, gestes de jardinage, bûches coupées, neige,
//!   orage, ciel visible, feu de camp allumé proche) et les synchronise au client via `etat::MUSIQUE`.
//! - **Client** : fait tourner la machine à états pure `domaine::musique::LecteurMusique`, joue les
//!   morceaux via `play_local_sound` sur `SoundSource::Music` avec fondus d'entrée/sortie de 3 s,
//!   coupe la musique vanilla seulement pendant que celle du mod joue (`sur_musique_jeu`), reste
//!   muette hors écran (`--offscreen`) tout en écrivant chaque changement au journal et dans
//!   `logs/realistic_survival-musique.txt`, et expose l'état en cours à `/survie`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    ClientHost, Heightmap, Holder, Host, HurtSource, ItemStack, LivingRef, MobCategory, MobRef,
    Music, PlayerRef, ServerHost, SoundAttenuation, SoundPlay, SoundRef, SoundSource, SoundState,
};

use crate::domaine::ambiance::ticks_vers_heure;
use crate::domaine::corps::EtatCorps;
use crate::domaine::musique::{
    self, ActionMusique, ContexteMusique, LecteurMusique, Morceau, Situation, TICS_PAR_SECONDE,
};
use crate::jeu::etat::{
    self, ActiviteMusique, MUSIQUE, MUSIQUE_CIEL, MUSIQUE_FEU_CAMP, MUSIQUE_NEIGE, MUSIQUE_ORAGE,
};
use crate::jeu::{client, ecran_titre, lecture, serveur, vent};

/// Journal dédié lisible dans le dossier `logs/` de l'instance (comme l'écran titre et le bouleau).
const RAPPORT: &str = "logs/realistic_survival-musique.txt";
/// Volume de départ quasi nul pour un fondu d'entrée (un volume 0 serait ignoré par le moteur).
const VOLUME_DEPART_FONDU: f32 = 0.001;
/// Limite de pistes en cours d'extinction conservées simultanément.
const MAX_EXTINCTIONS: usize = 4;
/// Plafond de joueurs suivis simultanément côté serveur (protection contre faux joueurs).
const MAX_JOUEURS_SUIVIS: usize = 4096;
/// Délai minimal entre deux synchronisations `MUSIQUE` hors premier envoi (limite le débit réseau).
const INTERVALLE_SYNC_TICS: i64 = 5;
/// Rayon maximal sondé autour du joueur pour trouver un feu de camp allumé.
const RAYON_FEU_CAMP_MAX: i32 = 12;

// ========================================================================= CÔTÉ SERVEUR

/// État serveur par joueur : compteurs d'événements et drapeaux météo/feu, synchronisés vers `MUSIQUE`.
#[derive(Clone, Copy, Debug, Default)]
struct EtatServeurJoueur {
    activite: ActiviteMusique,
    dernier_combat_tic: i64,
    dernier_jardinage: Option<([i32; 3], i64)>,
    dernier_envoi_tic: Option<i64>,
    dernier_feu_trouve: Option<[i32; 3]>,
    dernier_sondage_feu: Option<([i32; 3], i64, bool)>,
    sale: bool,
}

fn suivi_serveur_actif() -> bool {
    let r = etat::reglages();
    r.modules.ambiance && r.musique.actif
}

/// Correspondance numéro d'entité réseau -> UUID de joueur (pour les hooks qui ne donnent qu'un `i32`/`u32`).
static JOUEURS_ENTITE: LazyLock<Mutex<HashMap<u32, u128>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// Signaux serveur en mémoire par UUID de joueur.
static SERVEUR: LazyLock<Mutex<HashMap<u128, EtatServeurJoueur>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn enregistrer_entite(entite_id: u32, uuid: u128) {
    let mut table = etat::verrou(&JOUEURS_ENTITE);
    if table.get(&entite_id) == Some(&uuid) {
        return;
    }
    table.retain(|e, u| *u != uuid || *e == entite_id);
    if table.len() < MAX_JOUEURS_SUIVIS {
        table.insert(entite_id, uuid);
    }
}

fn uuid_de_l_entite(entite_id: u32) -> Option<u128> {
    etat::verrou(&JOUEURS_ENTITE).get(&entite_id).copied()
}

/// Générateur d'identifiants de session non nuls pour détecter toute réinitialisation de `MUSIQUE`.
static PROCHAINE_GENERATION: LazyLock<AtomicU32> =
    LazyLock::new(|| AtomicU32::new(((graine_session() as u32) | 1).max(1)));

fn nouvelle_generation() -> u32 {
    loop {
        let g = PROCHAINE_GENERATION.fetch_add(1, Ordering::Relaxed);
        if g != 0 {
            return g;
        }
    }
}

fn entree_serveur(
    s: &mut HashMap<u128, EtatServeurJoueur>,
    uuid: u128,
) -> Option<&mut EtatServeurJoueur> {
    if !s.contains_key(&uuid) {
        if s.len() >= MAX_JOUEURS_SUIVIS {
            return None;
        }
        s.insert(
            uuid,
            EtatServeurJoueur {
                activite: ActiviteMusique {
                    generation: nouvelle_generation(),
                    ..ActiviteMusique::default()
                },
                sale: true,
                ..EtatServeurJoueur::default()
            },
        );
    }
    s.get_mut(&uuid)
}

/// Marque un événement de combat pour `uuid` (borné à 1 incrément par seconde hors premier coup).
fn marquer_combat_uuid(uuid: u128, game_time: i64) {
    let mut s = etat::verrou(&SERVEUR);
    let Some(e) = entree_serveur(&mut s, uuid) else {
        return;
    };
    if game_time.saturating_sub(e.dernier_combat_tic) >= TICS_PAR_SECONDE as i64 || e.activite.combat_seq == 0 {
        e.activite.combat_seq = e.activite.combat_seq.wrapping_add(1).max(1);
        e.dernier_combat_tic = game_time;
        e.sale = true;
    }
}

/// Marque un geste de jardinage (houe, semis, récolte) pour `uuid`, dédoublonné sur `(pos, tic)`
/// pour qu'un même clic ne compte jamais double.
pub fn marquer_jardinage_en(uuid: u128, pos: [i32; 3], game_time: i64) {
    let mut s = etat::verrou(&SERVEUR);
    let Some(e) = entree_serveur(&mut s, uuid) else {
        return;
    };
    if let Some((p, t)) = e.dernier_jardinage
        && p == pos
        && game_time.abs_diff(t) <= 5
    {
        return;
    }
    e.dernier_jardinage = Some((pos, game_time));
    e.activite.jardinage_seq = e.activite.jardinage_seq.wrapping_add(1).max(1);
    e.sale = true;
}

/// Marque un geste de jardinage (houe sur litière, etc.) pour `uuid`.
pub fn marquer_jardinage(uuid: u128, pos: [i32; 3]) {
    if !suivi_serveur_actif() {
        return;
    }
    marquer_jardinage_en(uuid, pos, etat::game_time());
}

/// Marque une bûche coupée pour `uuid`.
fn marquer_bucheronnage(uuid: u128) {
    let mut s = etat::verrou(&SERVEUR);
    let Some(e) = entree_serveur(&mut s, uuid) else {
        return;
    };
    e.activite.bucheronnage_seq = e.activite.bucheronnage_seq.wrapping_add(1).max(1);
    e.sale = true;
}

/// Appelé depuis `serveur::montrer_le_lieu` : réutilise la météo déjà calculée sans relire le monde.
pub fn noter_meteo(uuid: u128, neige: bool, orage: bool, ciel_visible: bool) {
    if !suivi_serveur_actif() {
        return;
    }
    let mut s = etat::verrou(&SERVEUR);
    let Some(e) = entree_serveur(&mut s, uuid) else {
        return;
    };
    let mut d = e.activite.drapeaux & MUSIQUE_FEU_CAMP;
    if neige {
        d |= MUSIQUE_NEIGE;
    }
    if orage {
        d |= MUSIQUE_ORAGE;
    }
    if ciel_visible {
        d |= MUSIQUE_CIEL;
    }
    if d != e.activite.drapeaux {
        e.activite.drapeaux = d;
        e.sale = true;
    }
}

/// Hook `player_tick_post` (à chaque tic serveur) : tient la correspondance entité/UUID et envoie
/// les événements neufs (combat, jardinage, bûcheronnage) avec limitation de débit réseau.
pub fn maintenir_serveur(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    enregistrer_entite(player.entity().id(), uuid);
    if serveur::en_arrivee(uuid) || !suivi_serveur_actif() {
        return;
    }
    let tic = etat::game_time();
    let a_envoyer = {
        let mut s = etat::verrou(&SERVEUR);
        s.get_mut(&uuid).and_then(|e| {
            let pret = e
                .dernier_envoi_tic
                .is_none_or(|t| tic.abs_diff(t) >= INTERVALLE_SYNC_TICS as u64);
            if e.sale && pret {
                e.sale = false;
                e.dernier_envoi_tic = Some(tic);
                Some(e.activite)
            } else {
                None
            }
        })
    };
    if let Some(act) = a_envoyer {
        serveur::ecrire_si_change(host, &MUSIQUE, Holder::Player(uuid), act);
    }
}

/// Hook `player_tick_post` (une fois par seconde) : sonde les monstres hostiles visant le joueur à
/// portée et la proximité d'un feu de camp allumé.
pub fn seconde_serveur(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    enregistrer_entite(player.entity().id(), uuid);
    if serveur::en_arrivee(uuid) {
        return;
    }
    let r = etat::reglages();
    if !r.modules.ambiance || !r.musique.actif {
        return;
    }
    let (Some(level), Some(pos)) = (player.level(host), player.entity().position(host)) else {
        return;
    };
    if pos.iter().any(|c| !c.is_finite()) {
        return;
    }
    let game_time = etat::game_time();

    // 1. Monstres hostiles visant ce joueur à `distance_combat` blocs ou moins.
    //    On teste d'abord `mob` -> `target` -> `distance` avant `est_hostile` (évite 3 appels FFI
    //    par item, orbe d'XP ou animal passif).
    if r.musique.situation_active(Situation::Combat) {
        let dist = f64::from(r.musique.distance_combat.clamp(1.0, 128.0));
        let min = [pos[0] - dist, pos[1] - dist, pos[2] - dist];
        let max = [pos[0] + dist, pos[1] + dist, pos[2] + dist];
        let joueur_id = player.entity().id();
        let dist_carree = dist * dist;
        if let Some(entites) = level.entities_in(host, min, max) {
            for e in entites {
                if e.id() == joueur_id {
                    continue;
                }
                let Some(mob) = host.mob(e) else {
                    continue;
                };
                if mob.target(host).is_none_or(|cible| cible.id() != joueur_id) {
                    continue;
                }
                if !e.distance_to_sqr(host, pos).is_some_and(|d2| d2 <= dist_carree) {
                    continue;
                }
                if est_hostile(host, e) {
                    marquer_combat_uuid(uuid, game_time);
                    break;
                }
            }
        }
    }

    // 2. Feu de camp allumé dans `rayon_feu_camp` blocs (sondé la nuit seulement, avec cache du
    //    dernier feu trouvé et intervalle de 3 s sur le balayage complet).
    let day_time = level.day_time(host).unwrap_or_else(|| etat::monde().day_time);
    let heure = ticks_vers_heure(day_time);
    let de_nuit = !crate::domaine::climat::de_jour(heure);
    let (feu_cache, sondage_cache) = {
        let s = etat::verrou(&SERVEUR);
        s.get(&uuid)
            .map(|e| (e.dernier_feu_trouve, e.dernier_sondage_feu))
            .unwrap_or((None, None))
    };
    let (feu_camp, nouveau_feu_cache, nouveau_sondage) =
        if de_nuit && r.musique.situation_active(Situation::VeilleeAuFeu) {
            let centre = [
                pos[0].floor().clamp(-30_000_000.0, 30_000_000.0) as i32,
                pos[1].floor().clamp(-2_048.0, 2_048.0) as i32,
                pos[2].floor().clamp(-30_000_000.0, 30_000_000.0) as i32,
            ];
            let rayon = (r.musique.rayon_feu_camp as i32).clamp(1, RAYON_FEU_CAMP_MAX);
            // Fast path : vérifier en 1 appel FFI le dernier feu de camp connu.
            if let Some(p) = feu_cache
                && dans_rayon_feu(centre, p, rayon)
                && est_feu_camp_allume(host, level, p)
            {
                (true, Some(p), Some((centre, game_time, true)))
            } else if let Some((c_prec, t_prec, res_prec)) = sondage_cache
                && game_time.abs_diff(t_prec) < 3 * TICS_PAR_SECONDE
                && (c_prec[0] - centre[0]).abs() <= 1
                && (c_prec[2] - centre[2]).abs() <= 1
                && (c_prec[1] - centre[1]).abs() <= 1
            {
                (res_prec, feu_cache, sondage_cache)
            } else {
                let trouve = trouver_feu_de_camp_proche(host, level, centre, rayon);
                (trouve.is_some(), trouve, Some((centre, game_time, trouve.is_some())))
            }
        } else {
            (false, None, None)
        };

    let act = {
        let mut s = etat::verrou(&SERVEUR);
        let Some(e) = entree_serveur(&mut s, uuid) else {
            return;
        };
        e.dernier_feu_trouve = nouveau_feu_cache;
        e.dernier_sondage_feu = nouveau_sondage;
        let avant = e.activite.drapeaux;
        if feu_camp {
            e.activite.drapeaux |= MUSIQUE_FEU_CAMP;
        } else {
            e.activite.drapeaux &= !MUSIQUE_FEU_CAMP;
        }
        let change = e.activite.drapeaux != avant || e.sale;
        if change {
            e.sale = false;
            e.dernier_envoi_tic = Some(game_time);
        }
        change.then_some(e.activite)
    };
    if let Some(act) = act {
        serveur::ecrire_si_change(host, &MUSIQUE, Holder::Player(uuid), act);
    }
}

fn est_hostile(host: &dyn Host, entite: mod_api::EntityRef) -> bool {
    if entite.classification(host) == Some(MobCategory::Monster) {
        return true;
    }
    entite
        .kind(host)
        .is_some_and(|k| host.entity_type_is_enemy(&k.id(host)))
}

fn dans_rayon_feu(centre: [i32; 3], p: [i32; 3], rayon: i32) -> bool {
    let dx = i64::from(p[0]) - i64::from(centre[0]);
    let dz = i64::from(p[2]) - i64::from(centre[2]);
    let dy = i64::from(p[1]) - i64::from(centre[1]);
    dx * dx + dz * dz <= i64::from(rayon) * i64::from(rayon) && (-2..=3).contains(&dy)
}

fn est_feu_camp_allume(host: &dyn Host, level: mod_api::LevelRef, p: [i32; 3]) -> bool {
    lecture::bloc_a(host, level, p).is_some_and(|info| {
        info.allume
            && matches!(
                info.nom.as_ref(),
                "minecraft:campfire" | "minecraft:soul_campfire"
            )
    })
}

/// Renvoie la position d'un feu de camp (normal ou des âmes) allumé dans le rayon demandé.
fn trouver_feu_de_camp_proche(
    host: &dyn Host,
    level: mod_api::LevelRef,
    centre: [i32; 3],
    rayon: i32,
) -> Option<[i32; 3]> {
    let r2 = rayon * rayon;
    for dx in -rayon..=rayon {
        let Some(x) = centre[0].checked_add(dx) else {
            continue;
        };
        for dz in -rayon..=rayon {
            if dx * dx + dz * dz > r2 {
                continue;
            }
            let Some(z) = centre[2].checked_add(dz) else {
                continue;
            };
            for dy in -2..=3 {
                let Some(y) = centre[1].checked_add(dy) else {
                    continue;
                };
                let p = [x, y, z];
                if est_feu_camp_allume(host, level, p) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Hook `living_damage_post` : coup reçu par un joueur d'une autre entité ou d'un projectile
/// (pas l'auto-dégât, ni la faim, la chute ou l'hypothermie) ; si l'attaquant est aussi un joueur
/// (JcJ), marque les deux en combat.
pub fn sur_degats(entity: i32, source: &HurtSource<'_>) {
    if !suivi_serveur_actif() || entity == source.causing {
        return;
    }
    let de_combattant = source.causing > 0 || source.direct > 0;
    if !de_combattant {
        return;
    }
    let tic = etat::game_time();
    if let Ok(eid) = u32::try_from(entity)
        && let Some(uuid_victime) = uuid_de_l_entite(eid)
    {
        marquer_combat_uuid(uuid_victime, tic);
        if source.causing > 0
            && let Ok(cid) = u32::try_from(source.causing)
            && let Some(uuid_attaquant) = uuid_de_l_entite(cid)
        {
            marquer_combat_uuid(uuid_attaquant, tic);
        }
    }
}

/// Hook `attack_entity` : un joueur frappe une créature hostile, un autre joueur ou un mob qui le
/// cible déjà (pas les animaux passifs de la ferme ni les porte-armures).
pub fn sur_attaque(host: &mut dyn ServerHost, entity: i32, kind: &str) {
    if !suivi_serveur_actif() || kind == "minecraft:armor_stand" {
        return;
    }
    let Some(joueur) = host.players().acting_player() else {
        return;
    };
    let uuid = joueur.uuid();
    if host.player(uuid).is_none() {
        return;
    }
    let Ok(eid) = u32::try_from(entity) else {
        return;
    };
    let joueur_id = joueur.entity().id();
    if eid == joueur_id {
        return;
    }
    let Some(cible) = host.entity(eid) else {
        return;
    };
    let est_adversaire = uuid_de_l_entite(eid).is_some()
        || est_hostile(host, cible)
        || host
            .mob(cible)
            .and_then(|m| m.target(host))
            .is_some_and(|t| t.id() == joueur_id);
    if est_adversaire {
        marquer_combat_uuid(uuid, etat::game_time());
    }
}

/// Hook `living_change_target` : un monstre hostile prend un joueur pour cible à portée.
pub fn sur_cible_monstre(host: &dyn Host, mob: MobRef, nouvelle_cible: Option<LivingRef>) {
    if !suivi_serveur_actif() {
        return;
    }
    let Some(cible) = nouvelle_cible else {
        return;
    };
    let Some(uuid) = uuid_de_l_entite(cible.id()) else {
        return;
    };
    if !est_hostile(host, mob.entity()) {
        return;
    }
    let r = etat::reglages();
    let dist = f64::from(r.musique.distance_combat.clamp(1.0, 128.0));
    if let Some(pos_cible) = cible.entity().position(host)
        && mob.entity().distance_to_sqr(host, pos_cible).is_some_and(|d2| d2 <= dist * dist)
    {
        marquer_combat_uuid(uuid, etat::game_time());
    }
}

/// Appelé depuis `right_click_block` (serveur uniquement, `priority = i32::MIN`) : labourage à la
/// houe, semis de graine/plant ou récolte de baies mûres au clic droit.
pub fn sur_clic_jardinage(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], stack: Option<&ItemStack>) {
    if !suivi_serveur_actif() || host.player(player.uuid()).is_none() {
        return;
    }
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    let bloc = lecture::info(host, state);
    // Récolte de buisson à baies sucrées au clic droit (uniquement s'il porte des baies mûres).
    if bloc.nom.as_ref() == "minecraft:sweet_berry_bush" {
        if host
            .block_state_string(state)
            .is_some_and(|s| musique::buisson_baies_mur(&s))
        {
            marquer_jardinage(player.uuid(), pos);
        }
        return;
    }
    if !player.may_build(host).unwrap_or(false) {
        return;
    }
    let Some(s) = stack else {
        return;
    };
    let id = s.item().id(host);
    if musique::est_semis_valide(&id, &bloc.nom) {
        marquer_jardinage(player.uuid(), pos);
        return;
    }
    if musique::est_labourage_valide(&id, &bloc.nom) {
        let dessus_libre = bloc.nom.as_ref().ends_with("rooted_dirt")
            || pos[1]
                .checked_add(1)
                .and_then(|y| lecture::bloc_a(host, level, [pos[0], y, pos[2]]))
                .is_some_and(|b| b.air);
        if dessus_libre {
            marquer_jardinage(player.uuid(), pos);
        }
    }
}

/// Appelé depuis `player_destroyed_block` : bûche abattue (bûcheronnage) ou culture récoltée (jardinage).
pub fn sur_bloc_casse(player: Option<PlayerRef>, pos: [i32; 3], nom_bloc: &str) {
    if !suivi_serveur_actif() {
        return;
    }
    let Some(j) = player else {
        return;
    };
    if musique::est_buche(nom_bloc) {
        marquer_bucheronnage(j.uuid());
    } else if musique::est_bloc_culture(nom_bloc) {
        marquer_jardinage(j.uuid(), pos);
    }
}

/// Déconnexion ou clonage de joueur : oublie ses tables serveur.
pub fn oublier_serveur(uuid: u128) {
    etat::verrou(&JOUEURS_ENTITE).retain(|_, u| *u != uuid);
    etat::verrou(&SERVEUR).remove(&uuid);
}

/// Arrêt du serveur : vide les tables serveur (le monde suivant repart de zéro).
pub fn oublier_le_monde() {
    etat::verrou(&JOUEURS_ENTITE).clear();
    etat::verrou(&SERVEUR).clear();
}

// ========================================================================= CÔTÉ CLIENT

struct PisteAudio {
    handle: Option<SoundRef>,
    /// Fondu d'entrée en attente que la piste passe à `SoundState::Playing` : `(volume_cible, tics)`.
    fondu_entree: Option<(f32, u32)>,
    volume_applique: f32,
}

struct EtatClient {
    lecteur: LecteurMusique,
    tic: u64,
    joueur_local: Option<u128>,
    piste: Option<PisteAudio>,
    extinctions: Vec<SoundRef>,
    ecran_mort_ouvert: bool,
    seq_initialisees: bool,
    generation: u32,
    combat_seq: u32,
    jardinage_seq: u32,
    bucheronnage_seq: u32,
    /// Cache `(col_x, col_z, tic, surface_y)` pour ne pas interroger `client_surface_heights` à 20 Hz.
    cache_surface: Option<(i32, i32, u64, f32)>,
}

impl Default for EtatClient {
    fn default() -> Self {
        EtatClient {
            lecteur: LecteurMusique::new(graine_session()),
            tic: 0,
            joueur_local: None,
            piste: None,
            extinctions: Vec::new(),
            ecran_mort_ouvert: false,
            seq_initialisees: false,
            generation: 0,
            combat_seq: 0,
            jardinage_seq: 0,
            bucheronnage_seq: 0,
            cache_surface: None,
        }
    }
}

/// Écart de compteur maximal accepté entre deux ticks client (au-delà, c'est un retour à zéro ou
/// une resynchronisation serveur qui ne doit jamais déclencher de faux événements).
const DELTA_SEQ_MAX: u32 = 64;

fn appliquer_activite_client(
    c: &mut EtatClient,
    act: ActiviteMusique,
    tic: u64,
    rm: &crate::domaine::musique::ReglagesMusique,
) {
    if !c.seq_initialisees || act.generation == 0 || act.generation != c.generation {
        c.generation = act.generation;
        c.combat_seq = act.combat_seq;
        c.jardinage_seq = act.jardinage_seq;
        c.bucheronnage_seq = act.bucheronnage_seq;
        c.seq_initialisees = true;
        return;
    }
    let dc = act.combat_seq.wrapping_sub(c.combat_seq);
    if act.combat_seq != 0 && (1..=DELTA_SEQ_MAX).contains(&dc) {
        c.lecteur.signaler_combat(tic, rm);
    }
    c.combat_seq = act.combat_seq;

    let dj = act.jardinage_seq.wrapping_sub(c.jardinage_seq);
    if act.jardinage_seq != 0 && (1..=DELTA_SEQ_MAX).contains(&dj) {
        c.lecteur.signaler_jardinage(tic, dj.min(16), rm);
    }
    c.jardinage_seq = act.jardinage_seq;

    let db = act.bucheronnage_seq.wrapping_sub(c.bucheronnage_seq);
    if act.bucheronnage_seq != 0 && (1..=DELTA_SEQ_MAX).contains(&db) {
        c.lecteur.signaler_bucheronnage(tic, db.min(16), rm);
    }
    c.bucheronnage_seq = act.bucheronnage_seq;
}

fn graine_session() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(0x4D55_5349_4B00);
    h.finish()
}

static CLIENT: LazyLock<Mutex<EtatClient>> = LazyLock::new(|| Mutex::new(EtatClient::default()));

/// Plafond de lignes écrites par session dans `logs/realistic_survival-musique.txt`.
const MAX_LIGNES_RAPPORT: usize = 2000;
static RAPPORT_INIT: AtomicBool = AtomicBool::new(false);
static RAPPORT_LIGNES: AtomicUsize = AtomicUsize::new(0);

/// Formate un horodatage de jeu compact (`J1 06:30`) pour le journal musique.
fn horodatage_jeu(jour: i64, heure_solaire: f32) -> String {
    let h = if heure_solaire.is_finite() {
        heure_solaire.rem_euclid(24.0)
    } else {
        0.0
    };
    let hh = (h.floor() as u32) % 24;
    let mm = (((h - h.floor()) * 60.0).floor() as u32).min(59);
    format!("J{} {:02}:{:02}", jour.saturating_add(1), hh, mm)
}

/// Écrit une ligne au journal du mod et dans `logs/realistic_survival-musique.txt` (créé/tronqué en
/// début de session et plafonné à `MAX_LIGNES_RAPPORT` lignes).
fn rapport(ligne: &str) {
    use std::io::Write;
    serveur::journal(&format!("musique : {ligne}"));
    let n = RAPPORT_LIGNES.fetch_add(1, Ordering::Relaxed);
    if n > MAX_LIGNES_RAPPORT {
        return;
    }
    let premiere = !RAPPORT_INIT.swap(true, Ordering::Relaxed);
    if premiere
        && let Some(parent) = std::path::Path::new(RAPPORT).parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        serveur::journal_une_fois("musique_log_dir", &format!("musique : impossible de créer {} ({e})", parent.display()));
        return;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true);
    if premiere {
        opts.write(true).truncate(true);
    } else {
        opts.append(true);
    }
    match opts.open(RAPPORT) {
        Ok(mut f) => {
            if n == MAX_LIGNES_RAPPORT {
                let _ = writeln!(f, "--- journal musique tronqué après {MAX_LIGNES_RAPPORT} lignes ---");
            } else {
                let _ = writeln!(f, "{ligne}");
            }
        }
        Err(e) => {
            serveur::journal_une_fois("musique_log_io", &format!("musique : écriture dans {RAPPORT} refusée ({e})"));
        }
    }
}

fn rapport_en(jour: i64, heure_solaire: f32, ligne: &str) {
    rapport(&format!("[{}] {}", horodatage_jeu(jour, heure_solaire), ligne));
}

/// Hook `screen_opening` : repère l'ouverture ou la fermeture de l'écran de mort.
pub fn sur_ecran_ouvert(nouvel_ecran_id: &str) {
    etat::verrou(&CLIENT).ecran_mort_ouvert = nouvel_ecran_id == "death";
}

/// Hook `screen_closing` : repère la fermeture de l'écran de mort.
pub fn sur_ecran_ferme(ecran_id: &str) {
    if ecran_id == "death" {
        etat::verrou(&CLIENT).ecran_mort_ouvert = false;
    }
}

/// Hook `music` : appelé après `ecran_titre::musique`.
///
/// - Laisse la musique de l'écran titre intacte.
/// - Hors écran (`--offscreen`), coupe aussi la musique vanilla.
/// - En partie, remplace la musique du jeu **seulement** pendant que celle du mod joue (ou sort en fondu).
pub fn sur_musique_jeu(_host: &dyn ClientHost, music: &mut Option<Music>, volume: &mut f32) {
    if music
        .as_ref()
        .is_some_and(|m| m.sound == ecran_titre::MUSIQUE_MENU || m.sound == ecran_titre::MUSIQUE_TITRE)
    {
        return;
    }
    if ecran_titre::hors_ecran() {
        *music = None;
        *volume = 0.0;
        return;
    }
    let occupe = {
        let c = etat::verrou(&CLIENT);
        c.lecteur.joue() || !c.extinctions.is_empty()
    };
    if occupe {
        *music = None;
        *volume = 0.0;
    }
}

/// Hook `client_tick_post` : met à jour le lecteur de musique et pilote les sons locaux.
pub fn tick_client(host: &mut dyn ClientHost) {
    let Some(joueur) = host.local_player() else {
        arreter_tout_client(host);
        return;
    };
    let uuid = joueur.uuid();
    let v = etat::vue_client();
    if !v.pret {
        return;
    }
    let Some(pos) = joueur.entity().position(host) else {
        return;
    };
    if pos.iter().any(|x| !x.is_finite()) {
        return;
    }

    let r = etat::reglages();
    let hors_ecran = ecran_titre::hors_ecran();
    let en_pause = host.is_paused();
    let day_time = client::jour_client(host);
    let heure_solaire = ticks_vers_heure(day_time);

    // Lecture de la pièce jointe `MUSIQUE` synchronisée par le serveur.
    let activite = match MUSIQUE.get_existing(host.attachments(), Holder::Player(uuid)) {
        Ok(Some(a)) => Some(a),
        _ => None,
    };

    // Écran de mort : par l'écran courant, le hook d'ouverture ou la vie à 0.
    let ecran_courant_mort = host.current_screen().is_some_and(|s| s.id == "death");
    let vie_nulle = host
        .living(joueur.entity())
        .and_then(|l| l.health(host))
        .is_some_and(|h| h <= 0.0);

    // Instants lus hors verrou `CLIENT` (aucun appel FFI ni second verrou sous `CLIENT`, S-M1).
    let vent_kmh = vent::vent_du_hud(v.etat.vent);
    let col_xz = (pos[0].floor() as i32, pos[2].floor() as i32);
    let (handle_piste, handles_extinction, cache_surface, tic_courant) = {
        let c = etat::verrou(&CLIENT);
        (
            c.piste.as_ref().and_then(|p| p.handle),
            c.extinctions.clone(),
            c.cache_surface,
            c.tic,
        )
    };

    // Profondeur sous la surface (pour la grotte), mise en cache par colonne et par seconde (F-m3).
    let (profondeur_surface, nouveau_cache_surface) = if v.sous_terre {
        let cache_valide = cache_surface.filter(|&(cx, cz, t, _)| {
            cx == col_xz.0 && cz == col_xz.1 && tic_courant.saturating_sub(t) < TICS_PAR_SECONDE
        });
        if let Some((_, _, _, surface_y)) = cache_valide {
            ((surface_y - pos[1] as f32).max(0.0), cache_valide)
        } else {
            let surface_y = match host.client_surface_heights(&[col_xz], Heightmap::MotionBlocking) {
                Ok(h) => h.first().and_then(|x| *x).map(|y| y as f32),
                Err(_) => None,
            };
            match surface_y {
                Some(sy) => (
                    (sy - pos[1] as f32).max(0.0),
                    Some((col_xz.0, col_xz.1, tic_courant, sy)),
                ),
                None => (0.0, None),
            }
        }
    } else {
        (0.0, None)
    };

    // Interroger les états audio hors verrou `CLIENT`.
    let etat_piste = handle_piste.map(|h| (h, h.state(host)));
    let extinctions_vivantes: Vec<SoundRef> = handles_extinction
        .into_iter()
        .filter(|h| !matches!(h.state(host), None | Some(SoundState::Stopped)))
        .collect();

    let etat_corps = if r.modules.temperature {
        v.etat.etat_corps(&r)
    } else {
        EtatCorps::Normal
    };

    let volume_cible = r.musique.volume_borne();

    // Calcul de l'action sous verrou `CLIENT` pur (zéro appel FFI, zéro verrou croisé).
    let (
        action,
        fin_naturelle,
        extinction_prec,
        arrets_immediats,
        fondu_a_lancer,
        ajustement_volume,
        couper_vanilla,
    ) = {
        let mut c = etat::verrou(&CLIENT);
        if c.joueur_local.is_some_and(|ancien| ancien != uuid) {
            *c = EtatClient::default();
        }
        c.joueur_local = Some(uuid);
        c.cache_surface = nouveau_cache_surface;
        if !en_pause {
            c.tic = c.tic.saturating_add(1);
        }
        let tic = c.tic;

        // Ne garder que les pistes en extinction encore vivantes.
        c.extinctions.retain(|h| extinctions_vivantes.contains(h));

        // Synchroniser les compteurs serveur (sans faux événements au premier paquet ni au reset).
        if let Some(act) = activite {
            appliquer_activite_client(&mut c, act, tic, &r.musique);
        }

        // Vérifier l'état de la piste audio en cours (lu hors verrou).
        let mut piste_terminee = false;
        let mut piste_en_attente = false;
        let mut fondu_a_lancer: Option<(SoundRef, f32, u32)> = None;
        let mut ajustement_volume: Option<(SoundRef, f32)> = None;
        if let Some(ref mut p) = c.piste
            && let Some(h) = p.handle
            && let Some((hs, etat_son)) = etat_piste
            && hs == h
        {
            match etat_son {
                Some(SoundState::Playing) => {
                    if let Some((vol, tics)) = p.fondu_entree.take() {
                        fondu_a_lancer = Some((h, vol, tics));
                        p.volume_applique = vol;
                    } else if volume_cible > 0.0 && (p.volume_applique - volume_cible).abs() > 0.01 {
                        ajustement_volume = Some((h, volume_cible));
                        p.volume_applique = volume_cible;
                    }
                }
                Some(SoundState::Waiting) => {
                    piste_en_attente = true;
                }
                Some(SoundState::Stopped) | None => {
                    piste_terminee = true;
                    p.handle = None;
                }
                Some(_) => {}
            }
        }

        let drapeaux = activite.map_or(0, |a| a.drapeaux);
        let neige = (drapeaux & MUSIQUE_NEIGE != 0) || v.etat.neige_dessinee;
        let orage = drapeaux & MUSIQUE_ORAGE != 0;
        let ciel_visible = if activite.is_some() {
            drapeaux & MUSIQUE_CIEL != 0
        } else {
            !v.etat.abri && !v.sous_terre
        };
        let pres_feu_camp = drapeaux & MUSIQUE_FEU_CAMP != 0;
        let ecran_mort = ecran_courant_mort || c.ecran_mort_ouvert || vie_nulle;

        let ctx = ContexteMusique {
            tic,
            jour: v.etat.jour,
            heure_solaire,
            famille: v.famille,
            sous_terre: v.sous_terre,
            profondeur_surface,
            abri: v.etat.abri,
            ciel_visible,
            neige,
            orage,
            vent_kmh,
            t_res: v.etat.t_res,
            etat_corps,
            ecran_mort,
            pres_feu_camp,
            position_xz: [pos[0], pos[2]],
            hors_ecran,
            en_pause,
        };

        let avant_en_cours = c
            .lecteur
            .etat(tic, &r.musique)
            .en_cours
            .map(|(s, m, _)| (s, m));
        let action = c.lecteur.avancer(&ctx, &r, piste_terminee);
        let fin_naturelle = if action.is_none() && !c.lecteur.joue() {
            avant_en_cours.map(|(s, m)| (s, m, c.lecteur.etat(tic, &r.musique).silence_restant_s))
        } else {
            None
        };

        let mut extinction_prec: Option<(SoundRef, u32)> = None;
        let mut arrets_immediats: Vec<SoundRef> = Vec::new();
        if let Some(ref a) = action {
            let fondu_sortie_s = match a {
                ActionMusique::Jouer { fondu_sortie_precedent_s, .. } => *fondu_sortie_precedent_s,
                ActionMusique::Arreter { fondu_sortie_s, .. } => *fondu_sortie_s,
            };
            if let Some(ancienne) = c.piste.take()
                && let Some(h) = ancienne.handle
            {
                let tics = musique::fondu_en_tics(fondu_sortie_s);
                if tics > 0 && !piste_en_attente {
                    extinction_prec = Some((h, tics));
                    c.extinctions.push(h);
                    while c.extinctions.len() > MAX_EXTINCTIONS {
                        arrets_immediats.push(c.extinctions.remove(0));
                    }
                } else {
                    arrets_immediats.push(h);
                }
            }
        }
        let couper_vanilla = matches!(action, Some(ActionMusique::Jouer { .. }))
            && extinction_prec.is_none()
            && c.extinctions.is_empty();
        (
            action,
            fin_naturelle,
            extinction_prec,
            arrets_immediats,
            fondu_a_lancer,
            ajustement_volume,
            couper_vanilla,
        )
    };

    // Appliquer les actions audio hors verrou.
    for h in arrets_immediats {
        let _ = h.stop(host);
    }
    if let Some((h, tics)) = extinction_prec
        && !h.fade(host, 0.0, tics)
    {
        let _ = h.stop(host);
        etat::verrou(&CLIENT).extinctions.retain(|x| *x != h);
    }
    if let Some((h, vol, tics)) = fondu_a_lancer {
        let _ = h.fade(host, vol, tics);
    }
    if let Some((h, vol)) = ajustement_volume {
        let _ = h.fade(host, vol, 10);
    }

    if let Some((sit, morceau, silence_s)) = fin_naturelle {
        let suite = if silence_s > 0 {
            format!("silence {silence_s}\u{a0}s")
        } else {
            "sans silence".into()
        };
        rapport_en(
            v.etat.jour,
            heure_solaire,
            &format!("fin — [{}] « {} » ({}), {}", sit.nom_fr(), morceau.nom_fr, morceau.slug, suite),
        );
    }

    if let Some(action) = action {
        match action {
            ActionMusique::Jouer { situation, morceau, fondu_entree_s, raison, .. } => {
                let muet = if hors_ecran { " [muette hors écran]" } else { "" };
                rapport_en(
                    v.etat.jour,
                    heure_solaire,
                    &format!(
                        "[{}] « {} » ({}) — {}{}",
                        situation.nom_fr(),
                        morceau.nom_fr,
                        morceau.slug,
                        raison,
                        muet
                    ),
                );
                if !hors_ecran {
                    if couper_vanilla {
                        // Évite la superposition avec une piste vanilla encore en cours.
                        let _ = host.sound_source_stop(SoundSource::Music);
                    }
                    let piste = lancer_son(host, morceau, volume_cible, fondu_entree_s);
                    let mut c = etat::verrou(&CLIENT);
                    if piste.handle.is_none() {
                        let tic = c.tic;
                        c.lecteur
                            .abandonner_piste(tic, &r.musique, musique::MotifMusique::AudioRefuse);
                        c.piste = None;
                    } else {
                        c.piste = Some(piste);
                    }
                } else {
                    etat::verrou(&CLIENT).piste = Some(PisteAudio {
                        handle: None,
                        fondu_entree: None,
                        volume_applique: volume_cible,
                    });
                }
            }
            ActionMusique::Arreter { raison, .. } => {
                rapport_en(v.etat.jour, heure_solaire, &format!("arrêt — {raison}"));
            }
        }
    }
}

fn lancer_son(host: &dyn ClientHost, morceau: &'static Morceau, volume_cible: f32, fondu_entree_s: f32) -> PisteAudio {
    let fondu_tics = musique::fondu_en_tics(fondu_entree_s);
    let depart = if fondu_tics > 0 { VOLUME_DEPART_FONDU.min(volume_cible) } else { volume_cible };
    let mut play = SoundPlay::ui(morceau.evenement);
    play.source = SoundSource::Music;
    play.volume = depart;
    play.attenuation = SoundAttenuation::None;
    play.relative = true;
    play.looping = false;
    let handle = host.play_local_sound(&play, 0);
    if handle.is_none() {
        rapport(&format!("lecture refusée pour {} ({})", morceau.slug, morceau.evenement));
    }
    PisteAudio {
        handle,
        fondu_entree: (fondu_tics > 0).then_some((volume_cible, fondu_tics)),
        volume_applique: depart,
    }
}

fn arreter_tout_client(host: &dyn ClientHost) {
    let a_couper: Vec<SoundRef> = {
        let mut c = etat::verrou(&CLIENT);
        c.lecteur.interrompre(musique::MotifMusique::JoueurAbsent);
        let mut v = Vec::new();
        if let Some(p) = c.piste.take()
            && let Some(h) = p.handle
        {
            v.push(h);
        }
        v.append(&mut c.extinctions);
        v
    };
    for h in a_couper {
        let _ = h.stop(host);
    }
}

/// Hook `client_disconnecting` : coupe les pistes et remet le lecteur à neuf pour la partie suivante.
pub fn oublier_client(host: &dyn ClientHost) {
    arreter_tout_client(host);
    *etat::verrou(&CLIENT) = EtatClient::default();
}

// ========================================================================= OBSERVABILITÉ (/survie)

fn situation_texte(s: Situation) -> mod_api::Text {
    crate::jeu::eau::message(&format!("musique_sit_{}", s.cle()), vec![])
}

fn morceau_texte(m: &'static Morceau) -> mod_api::Text {
    let cle = format!("musique_morceau_{}", m.slug.replace('-', "_"));
    crate::jeu::eau::message(&cle, vec![])
}

fn motif_texte(motif: &musique::MotifMusique) -> mod_api::Text {
    use crate::domaine::saisons::Famille;
    use crate::domaine::corps::EtatCorps;
    use crate::domaine::musique::MotifMusique as M;
    use crate::jeu::eau::message;
    use crate::jeu::format::nombre_texte;
    use mod_api::Text;

    match *motif {
        M::Aucune => message("musique_motif_aucune", vec![]),
        M::FinMorceau(m, s) => message("musique_motif_fin_morceau", vec![morceau_texte(m), situation_texte(s)]),
        M::AmbianceCoupee => message("musique_motif_ambiance_coupee", vec![]),
        M::MusiqueCoupee => message("musique_motif_musique_coupee", vec![]),
        M::VolumeNul => message("musique_motif_volume_nul", vec![]),
        M::SilenceNether => message("musique_motif_silence_nether", vec![]),
        M::SilenceEnd => message("musique_motif_silence_end", vec![]),
        M::SilenceSousTerre => message("musique_motif_silence_sous_terre", vec![]),
        M::SituationCoupee(s) => message("musique_motif_situation_coupee", vec![situation_texte(s)]),
        M::EcranMort => message("musique_motif_ecran_mort", vec![]),
        M::PassageSousTerre => message("musique_motif_passage_sous_terre", vec![]),
        M::RetourSurface => message("musique_motif_retour_surface", vec![]),
        M::FinCombat => message("musique_motif_fin_combat", vec![]),
        M::FinSituation(s) => message("musique_motif_fin_situation", vec![situation_texte(s)]),
        M::Grotte { profondeur, seuil } => {
            message("musique_motif_grotte", vec![nombre_texte(profondeur, 0), Text::literal(seuil.to_string())])
        }
        M::Corps(e) => message(
            match e {
                EtatCorps::Hypothermie => "musique_motif_corps_hypothermie",
                EtatCorps::HypothermieSevere => "musique_motif_corps_hypothermie_severe",
                EtatCorps::MortFroid => "musique_motif_corps_froid_mortel",
                EtatCorps::Hyperthermie => "musique_motif_corps_hyperthermie",
                EtatCorps::CoupDeChaleur => "musique_motif_corps_coup_de_chaleur",
                _ => "musique_motif_corps_chaleur_mortelle",
            },
            vec![],
        ),
        M::CombatEnCours => message("musique_motif_combat_en_cours", vec![]),
        M::SortieCombat => message("musique_motif_sortie_combat", vec![]),
        M::Blizzard { vent_kmh } => message("musique_motif_blizzard", vec![nombre_texte(vent_kmh, 0)]),
        M::GrandFroid { t_res, seuil, duree_s } => message(
            "musique_motif_grand_froid",
            vec![nombre_texte(t_res, 1), nombre_texte(seuil, 0), Text::literal(duree_s.to_string())],
        ),
        M::PaysChauds(fam) => message(
            match fam {
                Famille::Aride => "musique_motif_pays_chauds_aride",
                Famille::Tropicale => "musique_motif_pays_chauds_tropical",
                Famille::Savane => "musique_motif_pays_chauds_savane",
                _ => "musique_motif_pays_chauds_autre",
            },
            vec![],
        ),
        M::Jardinage => message("musique_motif_jardinage", vec![]),
        M::Bucheronnage => message("musique_motif_bucheronnage", vec![]),
        M::Veillee { deplacement } => {
            // Accord sur la valeur arrondie au dixième : 1,0 -> singulier partout ;
            // 0,0..0,9 et 1,1..1,9 -> singulier FR, pluriel EN ; >= 2,0 -> pluriel partout (E-M1 / F-M3).
            let dix = if deplacement.is_finite() { (deplacement.max(0.0) * 10.0).round() } else { 0.0 };
            let cle = if dix == 10.0 {
                "musique_motif_veillee_1"
            } else if dix < 20.0 {
                "musique_motif_veillee_0"
            } else {
                "musique_motif_veillee_n"
            };
            message(cle, vec![nombre_texte(deplacement, 1)])
        }
        M::Aube { jour } => message("musique_motif_aube", vec![Text::literal(jour.to_string())]),
        M::Crepuscule { jour } => message("musique_motif_crepuscule", vec![Text::literal(jour.to_string())]),
        M::NuitDehors => message("musique_motif_nuit_dehors", vec![]),
        M::Balade { dist, fenetre_s } => {
            let n = if dist.is_finite() { dist.max(0.0).round() as u32 } else { 0 };
            let cle = match n {
                0 => "musique_motif_balade_0",
                1 => "musique_motif_balade_1",
                _ => "musique_motif_balade_n",
            };
            message(cle, vec![nombre_texte(dist, 0), Text::literal(fenetre_s.to_string())])
        }
        M::AudioRefuse => message("musique_motif_audio_refuse", vec![]),
        M::JoueurAbsent => message("musique_motif_joueur_absent", vec![]),
    }
}

fn decrire_drapeaux(drapeaux: u8) -> mod_api::Text {
    use crate::jeu::eau::message;
    let mut parts = Vec::new();
    if drapeaux & MUSIQUE_CIEL != 0 {
        parts.push(message("musique_drapeau_ciel", vec![]));
    }
    if drapeaux & MUSIQUE_NEIGE != 0 {
        parts.push(message("musique_drapeau_neige", vec![]));
    }
    if drapeaux & MUSIQUE_ORAGE != 0 {
        parts.push(message("musique_drapeau_orage", vec![]));
    }
    if drapeaux & MUSIQUE_FEU_CAMP != 0 {
        parts.push(message("musique_drapeau_feu", vec![]));
    }
    if parts.is_empty() {
        message("musique_drapeau_aucun", vec![])
    } else {
        crate::jeu::format::joindre(parts, ", ")
    }
}

/// Ligne courte pour `/survie` / `/survie etat` (uniquement pour le joueur local en solo).
pub fn ligne_etat_court(uuid: u128) -> Option<mod_api::Text> {
    use crate::jeu::eau::message;
    use mod_api::Text;
    let r = etat::reglages();
    let etat_local = {
        let c = etat::verrou(&CLIENT);
        (c.joueur_local == Some(uuid)).then(|| c.lecteur.etat(c.tic, &r.musique))
    };
    let e = etat_local?;
    if !r.modules.ambiance {
        return Some(message("musique_coupee_ambiance", vec![]));
    }
    if !r.musique.actif {
        return Some(message("musique_coupee_actif", vec![]));
    }
    let muet = if e.hors_ecran { message("musique_muet_court", vec![]) } else { Text::literal("") };
    Some(match e.en_cours {
        Some((sit, morceau, _)) => message("musique_etat_joue", vec![morceau_texte(morceau), situation_texte(sit), muet]),
        None if e.silence_restant_s > 0 => {
            message("musique_etat_silence", vec![Text::literal(e.silence_restant_s.to_string()), muet])
        }
        None => message("musique_etat_aucune", vec![motif_texte(&e.derniere_raison), muet]),
    })
}

/// Détail complet pour `/survie musique`, traduit côté client.
pub fn lignes_debug(uuid: Option<u128>, operateur: bool) -> Vec<mod_api::Text> {
    use crate::jeu::eau::message;
    use crate::jeu::format::nombre_texte;
    use mod_api::Text;

    let r = etat::reglages();
    let rm = &r.musique;
    let mut lignes = Vec::new();

    let etat_local = uuid.and_then(|u| {
        let c = etat::verrou(&CLIENT);
        (c.joueur_local == Some(u)).then(|| c.lecteur.etat(c.tic, rm))
    });
    let prefixe_reglages = message(
        if uuid.is_some() && etat_local.is_none() {
            "musique_dbg_prefixe_serveur"
        } else {
            "musique_dbg_prefixe_mod"
        },
        vec![],
    );
    let statut = message(
        if !r.modules.ambiance {
            "musique_dbg_statut_ambiance"
        } else if !rm.actif {
            "musique_dbg_statut_actif"
        } else {
            "musique_dbg_statut_active"
        },
        vec![],
    );
    lignes.push(message(
        "musique_dbg_entete",
        vec![
            prefixe_reglages,
            statut,
            nombre_texte(rm.volume_borne() * 100.0, 0),
            nombre_texte(rm.fondu_s.clamp(0.0, 30.0), 1),
            Text::literal(rm.silence_min_s.to_string()),
            Text::literal(rm.silence_max_s.to_string()),
        ],
    ));
    lignes.push(message(
        "musique_dbg_lieux",
        vec![
            message(if rm.sous_terre { "musique_dbg_grotte_seule" } else { "musique_dbg_silence" }, vec![]),
            message(if rm.nether { "musique_dbg_dangers_seuls" } else { "musique_dbg_silence" }, vec![]),
            message(if rm.end { "musique_dbg_dangers_seuls" } else { "musique_dbg_silence" }, vec![]),
        ],
    ));

    if let Some(u) = uuid {
        if let Some(e) = etat_local {
            let muet = if e.hors_ecran { message("musique_muet_debug", vec![]) } else { Text::literal("") };
            match e.en_cours {
                Some((sit, morceau, raison)) => lignes.push(message(
                    "musique_dbg_en_cours_joue",
                    vec![morceau_texte(morceau), situation_texte(sit), motif_texte(&raison), muet],
                )),
                None if e.silence_restant_s > 0 => lignes.push(message(
                    "musique_dbg_en_cours_silence",
                    vec![Text::literal(e.silence_restant_s.to_string()), motif_texte(&e.derniere_raison), muet],
                )),
                None => lignes.push(message(
                    "musique_dbg_en_cours_aucune",
                    vec![motif_texte(&e.derniere_raison), muet],
                )),
            }
            let marche = if e.distance_balade.is_finite() { e.distance_balade.max(0.0).round() } else { 0.0 };
            let marche_cle = match marche as u32 {
                0 => "musique_dbg_bloc_0",
                1 => "musique_dbg_bloc_1",
                _ => "musique_dbg_bloc_n",
            };
            let marche_txt = message(marche_cle, vec![nombre_texte(marche, 0)]);
            let flag = |b: bool| message(if b { "musique_dbg_actif" } else { "musique_dbg_non" }, vec![]);
            lignes.push(message(
                "musique_dbg_signaux",
                vec![
                    flag(e.combat_actif),
                    flag(e.jardinage_actif),
                    flag(e.bucheronnage_actif),
                    marche_txt,
                    Text::literal(rm.fenetre_balade_s.to_string()),
                ],
            ));
        } else {
            let s = etat::verrou(&SERVEUR);
            if let Some(sv) = s.get(&u) {
                let lieu = decrire_drapeaux(sv.activite.drapeaux);
                if operateur {
                    lignes.push(message(
                        "musique_dbg_signaux_serveur",
                        vec![
                            Text::literal(sv.activite.combat_seq.to_string()),
                            Text::literal(sv.activite.jardinage_seq.to_string()),
                            Text::literal(sv.activite.bucheronnage_seq.to_string()),
                            lieu,
                        ],
                    ));
                } else {
                    lignes.push(message("musique_dbg_client_lieu", vec![lieu]));
                }
            } else {
                lignes.push(message("musique_dbg_client_sans_signal", vec![]));
            }
        }
    }

    let coupees: Vec<Text> = Situation::TOUTES
        .iter()
        .copied()
        .filter(|s| !rm.situation_active(*s))
        .map(situation_texte)
        .collect();
    if !coupees.is_empty() {
        lignes.push(message("musique_dbg_coupees", vec![crate::jeu::format::joindre(coupees, ", ")]));
    }
    lignes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::musique::{MORCEAUX, Situation};

    #[test]
    fn sounds_json_et_fichiers_ogg_sont_complets_et_en_stream() {
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let json_chemin = racine.join("assets/realistic_survival/sounds.json");
        let texte = std::fs::read_to_string(&json_chemin).expect("sounds.json lisible");

        // `music.titre` préservé.
        assert!(texte.contains("\"music.titre\""));
        assert!(texte.contains("\"realistic_survival:music/titre\""));

        // Chaque situation a son événement groupé listant exactement ses morceaux.
        for s in Situation::TOUTES {
            let cle = format!("\"music.{}\": {{", s.cle());
            let debut = texte
                .find(&cle)
                .unwrap_or_else(|| panic!("événement de situation manquant : {cle}"));
            let bloc = &texte[debut..];
            let fin = bloc.find("\n  }").expect("fin d'objet JSON introuvable");
            let extrait = &bloc[..fin];
            let pistes = crate::domaine::musique::morceaux_de(s);
            assert_eq!(
                extrait.matches("\"stream\": true").count(),
                pistes.len(),
                "nombre de pistes incohérent dans {cle}"
            );
            for p in pistes {
                assert!(
                    extrait.contains(&format!("\"realistic_survival:music/{}\"", p.slug)),
                    "morceau {} absent du groupe {cle}",
                    p.slug
                );
            }
        }

        // Chaque morceau a son événement individuel, son fichier OGG non vide, et pas de doublon.
        let dossier_sons = racine.join("assets/realistic_survival/sounds/music");
        let mut attendus = std::collections::HashSet::new();
        attendus.insert("titre.ogg".to_string());
        for m in MORCEAUX {
            let cle_piste = m
                .evenement
                .strip_prefix("realistic_survival:")
                .expect("préfixe realistic_survival:");
            assert!(
                texte.contains(&format!("\"{cle_piste}\"")),
                "événement de piste manquant : {cle_piste}"
            );
            assert!(
                texte.contains(&format!("\"realistic_survival:music/{}\"", m.slug)),
                "référence audio manquante : {}",
                m.slug
            );
            let ogg = dossier_sons.join(format!("{}.ogg", m.slug));
            let meta = std::fs::metadata(&ogg)
                .unwrap_or_else(|_| panic!("fichier OGG manquant : {}", ogg.display()));
            assert!(meta.len() > 10_000, "fichier OGG trop petit : {}", ogg.display());
            attendus.insert(format!("{}.ogg", m.slug));
        }

        // Aucun fichier OGG étranger (ex. d'originaux/ ou archives-elevenlabs/).
        for entree in std::fs::read_dir(&dossier_sons).expect("dossier music lisible") {
            let nom = entree.expect("entrée valide").file_name().to_string_lossy().into_owned();
            assert!(attendus.contains(&nom), "fichier OGG inattendu embarqué : {nom}");
        }

        // Toutes les entrées utilisent `"stream": true`.
        let nb_stream = texte.matches("\"stream\": true").count();
        assert_eq!(
            nb_stream,
            1 + MORCEAUX.len() * 2,
            "chaque référence dans sounds.json doit être en stream"
        );
    }

    #[test]
    fn dedoublonnage_des_gestes_de_jardinage() {
        let uuid = 0xDEAD_BEEF_CAFE_0001_u128;
        oublier_serveur(uuid);
        marquer_jardinage_en(uuid, [10, 64, 20], 100);
        marquer_jardinage_en(uuid, [10, 64, 20], 102); // même bloc à 2 tics d'écart -> ignoré
        marquer_jardinage_en(uuid, [11, 64, 20], 102); // autre bloc -> compté
        let seq = etat::verrou(&SERVEUR).get(&uuid).map(|e| e.activite.jardinage_seq);
        oublier_serveur(uuid);
        assert_eq!(seq, Some(2));
    }

    #[test]
    fn reinitialisation_des_compteurs_musique_ne_declenche_aucun_faux_signal() {
        let rm = crate::domaine::musique::ReglagesMusique::default();
        let mut c = EtatClient::default();
        // Premier paquet avec compteurs déjà avancés.
        let init = ActiviteMusique {
            generation: 10,
            combat_seq: 8,
            jardinage_seq: 5,
            bucheronnage_seq: 4,
            drapeaux: 0,
        };
        appliquer_activite_client(&mut c, init, 100, &rm);
        let e = c.lecteur.etat(100, &rm);
        assert!(!e.combat_actif && !e.jardinage_actif && !e.bucheronnage_actif);

        // Réapparition : pièce remise à zéro (generation = 0, compteurs = 0).
        appliquer_activite_client(&mut c, ActiviteMusique::default(), 120, &rm);
        let e = c.lecteur.etat(120, &rm);
        assert!(!e.combat_actif && !e.jardinage_actif && !e.bucheronnage_actif);

        // Nouvelle génération serveur qui repart à (0, 0, 0).
        let nouvelle = ActiviteMusique {
            generation: 11,
            combat_seq: 0,
            jardinage_seq: 0,
            bucheronnage_seq: 0,
            drapeaux: MUSIQUE_CIEL,
        };
        appliquer_activite_client(&mut c, nouvelle, 140, &rm);
        let e = c.lecteur.etat(140, &rm);
        assert!(!e.combat_actif && !e.jardinage_actif && !e.bucheronnage_actif);

        // Un vrai coup et deux bûches sur la nouvelle génération déclenchent bien.
        let vrai = ActiviteMusique {
            generation: 11,
            combat_seq: 1,
            jardinage_seq: 0,
            bucheronnage_seq: 2,
            drapeaux: MUSIQUE_CIEL,
        };
        appliquer_activite_client(&mut c, vrai, 160, &rm);
        let e = c.lecteur.etat(160, &rm);
        assert!(e.combat_actif && !e.jardinage_actif && e.bucheronnage_actif);
    }

    #[test]
    fn les_situations_morceaux_et_motifs_se_traduisent_en_francais_et_en_anglais() {
        use crate::domaine::corps::EtatCorps;
        use crate::domaine::musique::MotifMusique as M;
        use crate::domaine::saisons::Famille;
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        for s in Situation::TOUTES {
            let t_fr = rendre(&situation_texte(s), &fr);
            let t_en = rendre(&situation_texte(s), &en);
            assert_eq!(t_fr, s.nom_fr());
            assert!(!t_en.contains("message.realistic_survival"), "{t_en}");
        }
        for m in MORCEAUX {
            assert_eq!(rendre(&morceau_texte(m), &fr), m.nom_fr);
            assert_eq!(rendre(&morceau_texte(m), &en), m.nom_en);
        }
        let premier = &MORCEAUX[0];
        let motifs = [
            M::Aucune,
            M::FinMorceau(premier, Situation::Mort),
            M::AmbianceCoupee,
            M::MusiqueCoupee,
            M::VolumeNul,
            M::SilenceNether,
            M::SilenceEnd,
            M::SilenceSousTerre,
            M::SituationCoupee(Situation::Balade),
            M::EcranMort,
            M::PassageSousTerre,
            M::RetourSurface,
            M::FinCombat,
            M::FinSituation(Situation::Combat),
            M::Grotte { profondeur: 24.0, seuil: 16 },
            M::Corps(EtatCorps::Hypothermie),
            M::Corps(EtatCorps::HypothermieSevere),
            M::Corps(EtatCorps::MortFroid),
            M::Corps(EtatCorps::Hyperthermie),
            M::Corps(EtatCorps::CoupDeChaleur),
            M::Corps(EtatCorps::MortChaud),
            M::CombatEnCours,
            M::SortieCombat,
            M::Blizzard { vent_kmh: 55.0 },
            M::GrandFroid { t_res: -12.5, seuil: -10.0, duree_s: 30 },
            M::PaysChauds(Famille::Aride),
            M::PaysChauds(Famille::Tropicale),
            M::PaysChauds(Famille::Savane),
            M::Jardinage,
            M::Bucheronnage,
            M::Veillee { deplacement: 0.4 },
            M::Veillee { deplacement: 3.2 },
            M::Aube { jour: 5 },
            M::Crepuscule { jour: 5 },
            M::NuitDehors,
            M::Balade { dist: 1.0, fenetre_s: 60 },
            M::Balade { dist: 45.0, fenetre_s: 60 },
            M::AudioRefuse,
            M::JoueurAbsent,
        ];
        for m in &motifs {
            let r_fr = rendre(&motif_texte(m), &fr);
            let r_en = rendre(&motif_texte(m), &en);
            assert!(!r_fr.contains("message.realistic_survival"), "{r_fr}");
            assert!(!r_en.contains("message.realistic_survival"), "{r_en}");
            let chars: Vec<char> = r_en.chars().collect();
            assert!(
                !chars.windows(3).any(|w| w[0].is_ascii_digit() && w[1] == ',' && w[2].is_ascii_digit()),
                "virgule française en anglais : {r_en}"
            );
        }
        // `/survie musique` complet en anglais et en français (branche sans état client).
        let dbg = lignes_debug(None, false);
        assert!(dbg.len() >= 2);
        assert!(rendre(&dbg[0], &en).starts_with("Mod music:"));
        assert!(rendre(&dbg[0], &fr).starts_with("Musique du mod\u{a0}:"));
        assert!(rendre(&dbg[1], &en).starts_with("Areas: underground"));
        // Accords du zéro et des décimaux en anglais vs français (E-M1 / F-M3).
        assert_eq!(rendre(&motif_texte(&M::Veillee { deplacement: 0.4 }), &en), "night by a campfire (moved 0.4 blocks)");
        assert_eq!(rendre(&motif_texte(&M::Veillee { deplacement: 0.4 }), &fr), "nuit près d'un feu de camp (déplacement 0,4\u{a0}bloc)");
        assert_eq!(rendre(&motif_texte(&M::Veillee { deplacement: 1.0 }), &en), "night by a campfire (moved 1.0 block)");
        assert_eq!(rendre(&motif_texte(&M::Veillee { deplacement: 1.96 }), &en), "night by a campfire (moved 2.0 blocks)");
        assert_eq!(rendre(&motif_texte(&M::Veillee { deplacement: 1.96 }), &fr), "nuit près d'un feu de camp (déplacement 2,0\u{a0}blocs)");
        assert_eq!(rendre(&motif_texte(&M::Balade { dist: 0.0, fenetre_s: 60 }), &en), "walking outdoors by day (0 blocks in 60 s)");
        assert_eq!(rendre(&motif_texte(&M::Balade { dist: 0.0, fenetre_s: 60 }), &fr), "marche dehors de jour (0\u{a0}bloc en 60\u{a0}s)");

        // `lignes_debug` côté serveur (joueur distant avec signaux enregistrés) : FR et EN (F-m2).
        let u = 0xABCD_1234_9999_u128;
        oublier_serveur(u);
        etat::verrou(&SERVEUR).insert(
            u,
            EtatServeurJoueur {
                activite: ActiviteMusique {
                    generation: 1,
                    combat_seq: 2,
                    jardinage_seq: 3,
                    bucheronnage_seq: 1,
                    drapeaux: MUSIQUE_CIEL | MUSIQUE_FEU_CAMP,
                },
                ..EtatServeurJoueur::default()
            },
        );
        let srv_op = lignes_debug(Some(u), true);
        let srv_joueur = lignes_debug(Some(u), false);
        oublier_serveur(u);
        assert!(rendre(srv_op.last().unwrap(), &en).contains("combat #2 · farming #3 · woodcutting #1 · conditions: open sky, campfire"));
        assert!(rendre(srv_joueur.last().unwrap(), &en).contains("conditions seen by server: open sky, campfire."));
        assert!(rendre(srv_joueur.last().unwrap(), &fr).contains("lieu vu du serveur\u{a0}: ciel visible, feu de camp."));
    }
}
