//! Traduit le monde d'Horizon en entrées du noyau.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use mod_api::{BlockState, EquipmentSlot, Host, LevelRef, LightLayer};

use crate::domaine::abri::{Cellule, LecteurBlocs, isolation_bloc};
use crate::domaine::climat::{self, Environnement, Profil, SourceVue};
use crate::domaine::saisons::famille_du_biome;
use crate::domaine::thermique;
use crate::domaine::vetements::Piece;
use crate::jeu::etat::{self, ClimatChunk, PARTAGE};

/// Ce qu'on retient d'un état de bloc, mis en cache par état.
#[derive(Clone, Debug)]
pub struct InfoBloc {
    /// Nom du bloc (`minecraft:oak_planks`), partagé : lu des milliers de fois par seconde.
    pub nom: Arc<str>,
    pub air: bool,
    /// Laisse passer l'air (air, porte ouverte, plante, torche…).
    pub passable: bool,
    pub ouvert: bool,
    pub allume: bool,
    /// Nombre de bougies d'un bloc de bougies (propriété `candles`), 0 sinon.
    pub bougies: u8,
    /// Couches d'une neige (`layers`) ou feuilles d'une litière (`segment_amount`), 0 sinon.
    pub couches: u8,
    /// Un feuillage posé par un joueur (`persistent=true`) : il ne fait pas de litière (lot « sol »).
    pub persistant: bool,
}

/// L'Overworld, seule dimension où le ciel a des saisons, de la neige et des feuilles mortes.
pub const OVERWORLD: &str = "minecraft:overworld";

/// Lu bien plus souvent qu'écrit (11 875 lectures pour une zone, une écriture par état nouveau) :
/// un verrou de lecture laisse les lectures se croiser sans s'attendre (O4).
static INFOS: LazyLock<std::sync::RwLock<HashMap<BlockState, InfoBloc>>> =
    LazyLock::new(|| std::sync::RwLock::new(HashMap::new()));

fn infos_lecture() -> std::sync::RwLockReadGuard<'static, HashMap<BlockState, InfoBloc>> {
    INFOS.read().unwrap_or_else(|e| {
        INFOS.clear_poison();
        e.into_inner()
    })
}

fn infos_ecriture() -> std::sync::RwLockWriteGuard<'static, HashMap<BlockState, InfoBloc>> {
    INFOS.write().unwrap_or_else(|e| {
        INFOS.clear_poison();
        e.into_inner()
    })
}

/// Nom et propriétés d'un état, lus une fois puis gardés.
pub fn info(host: &dyn Host, state: BlockState) -> InfoBloc {
    if let Some(i) = infos_lecture().get(&state).cloned() {
        return i;
    }
    let texte = host.block_state_string(state).unwrap_or_default();
    let i = info_de_texte(&texte);
    {
        let mut m = infos_ecriture();
        // Au-dessus du nombre d'états du jeu de base (environ 27 000) : le cache ne se vide que si des
        // mods ajoutent beaucoup de blocs.
        if m.len() > 65_536 {
            m.clear();
        }
        m.insert(state, i.clone());
    }
    i
}

/// Un tonneau (`barrel`) porte `open=true` quand un joueur regarde dedans, mais reste un cube
/// plein : il ne perce pas le mur d'un frigo (contre-revue FR-M2).
fn est_ouvert(court: &str, open_true: bool) -> bool {
    open_true && court != "barrel"
}

fn est_passable(court: &str, open_true: bool, props_neige: &str) -> bool {
    est_air(court) || est_ouvert(court, open_true) || laisse_passer_l_air(court) || neige_mince(court, props_neige)
}

fn info_de_texte(texte: &str) -> InfoBloc {
    let (nom, props) = match texte.split_once('[') {
        Some((n, p)) => (n.to_string(), p.trim_end_matches(']').to_string()),
        None => (texte.to_string(), String::new()),
    };
    let prop = |k: &str| props.split(',').any(|kv| kv == format!("{k}=true"));
    let court = nom.rsplit(':').next().unwrap_or(&nom).to_string();
    let air = est_air(&court);
    let ouvert = est_ouvert(&court, prop("open"));
    let passable = est_passable(&court, prop("open"), &props);
    let entier = |k: &str| {
        props
            .split(',')
            .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .and_then(|n| n.parse::<u8>().ok())
    };
    let bougies = entier("candles").unwrap_or(0).min(4);
    let couches = match court.as_str() {
        "snow" => entier("layers").unwrap_or(1).clamp(1, 8),
        "leaf_litter" => entier("segment_amount").unwrap_or(1).clamp(1, 4),
        _ => 0,
    };
    InfoBloc {
        nom: Arc::from(nom),
        air,
        passable,
        ouvert,
        allume: prop("lit"),
        bougies,
        couches,
        persistant: prop("persistent"),
    }
}

/// Blocs que l'air traverse : plantes, petits objets, liquides. Le reste fait paroi.
/// L'API ne dit pas si un état est plein ; on juge sur le nom (risque R8 de l'architecture).
pub fn laisse_passer_l_air(court: &str) -> bool {
    const EXACTS: &[&str] = &[
        "water",
        "sea_water",
        "lava",
        "short_grass",
        "tall_grass",
        "fern",
        "large_fern",
        "dead_bush",
        "barley",
        "rye",
        "winter_fleece",
        "shade_cloth",
        // Les feuilles mortes du sol des saisons : un tapis sans collision.
        "leaf_litter",
        "torch",
        "wall_torch",
        "copper_torch",
        "copper_wall_torch",
        "soul_torch",
        "soul_wall_torch",
        "redstone_torch",
        "redstone_wall_torch",
        "lever",
        "ladder",
        "vine",
        "sugar_cane",
        "cobweb",
        "fire",
        "soul_fire",
        "redstone_wire",
        "tripwire",
        "pumpkin_stem",
        "melon_stem",
        "attached_pumpkin_stem",
        "attached_melon_stem",
    ];
    const FINS: &[&str] = &[
        "_leaves",
        "_sapling",
        "_button",
        "_pressure_plate",
        "_sign",
        "_banner",
        "rail",
        "_flower",
        "_tulip",
        "_mushroom",
        "_vines",
        "_crop",
        "_bush",
    ];
    const CONTIENT: &[&str] = &[
        "wheat",
        "carrots",
        "potatoes",
        "beetroots",
        "flax",
        "flower",
        "grass_",
    ];
    EXACTS.contains(&court)
        || FINS.iter().any(|f| court.ends_with(f))
        || CONTIENT.iter().any(|c| court.contains(c)) && !court.ends_with("_block")
        || matches!(
            court,
            "dandelion"
                | "poppy"
                | "blue_orchid"
                | "allium"
                | "azure_bluet"
                | "oxeye_daisy"
                | "cornflower"
                | "lily_of_the_valley"
        )
}

/// Une neige laisse passer l'air jusqu'à tant de couches (une demi-hauteur de bloc) : un joueur
/// debout dans la neige n'est pas dans un mur. Plus épaisse, elle fait paroi. Une règle de la
/// chaleur, indépendante du plafond du sol des saisons (revue F7).
pub const COUCHES_MINCES: u8 = 4;

fn neige_mince(court: &str, props: &str) -> bool {
    court == "snow"
        && props
            .split(',')
            .find_map(|kv| kv.strip_prefix("layers="))
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| n <= COUCHES_MINCES)
}

/// L'état laisse-t-il passer l'air ? La même règle que `info`, lue d'un hook qui n'a que le
/// `LevelHost` (`block_changed`) : nom et propriétés par le registre, sans lire le monde.
pub fn passable_dans(level: &dyn mod_api::LevelHost, s: BlockState) -> bool {
    let Some(nom) = level.state_block(s) else { return false };
    let court = nom.rsplit(':').next().unwrap_or(nom);
    let couches = if court == "snow" { level.state_property(s, "layers").map(|c| format!("layers={c}")) } else { None };
    est_passable(court, level.state_property(s, "open") == Some("true"), couches.as_deref().unwrap_or(""))
}

/// Nom du bloc à une position, `None` si le chunk n'est pas chargé.
pub fn bloc_a(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<InfoBloc> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    level.block_state(host, pos).map(|s| info(host, s))
}

/// Lecteur de blocs pour la détection d'abri.
pub struct LecteurMonde<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
}

impl LecteurBlocs for LecteurMonde<'_> {
    fn cellule(&self, pos: [i32; 3]) -> Cellule {
        let Some(i) = bloc_a(self.host, self.level, pos) else {
            // Hors des chunks chargés : on considère la pièce ouverte.
            return Cellule::Ciel;
        };
        if i.passable {
            // La lumière du ciel traverse le verre : sous une verrière, `can_see_sky` est vrai alors
            // que la pièce est fermée. On remonte donc la colonne jusqu'à une paroi.
            if !self.level.can_see_sky(self.host, pos).unwrap_or(true) {
                return Cellule::Air;
            }
            for dy in 1..=32 {
                match bloc_a(self.host, self.level, [pos[0], pos[1] + dy, pos[2]]) {
                    Some(b) if !b.passable => return Cellule::Air,
                    Some(_) => {}
                    None => break,
                }
            }
            Cellule::Ciel
        } else {
            let (isolation, verre) = isolation_bloc(&i.nom).unwrap_or((1.5, false));
            Cellule::Paroi { isolation, verre }
        }
    }
}

/// Température et humidité vanilla d'un biome. Une valeur non finie ou démesurée (biome de mod
/// mal déclaré) est remplacée par celle d'une plaine, pour qu'aucun NaN n'entre dans le climat.
fn proprietes(host: &dyn Host, level: LevelRef, biome: &str) -> (f32, f32) {
    let (t, h) = level
        .biome_properties(host, biome)
        .map(|p| (p.temperature, p.downfall))
        .unwrap_or((0.8, 0.4));
    let t = if t.is_finite() {
        t.clamp(-2.0, 3.0)
    } else {
        0.8
    };
    let h = if h.is_finite() {
        h.clamp(0.0, 1.0)
    } else {
        0.4
    };
    (t, h)
}

/// L'air, sous ses trois noms (chemin seul ou identifiant complet).
pub fn est_air(nom: &str) -> bool {
    matches!(nom.rsplit(':').next().unwrap_or(nom), "air" | "cave_air" | "void_air")
}

/// L'herbe cassée en `pos` donne-t-elle des graines d'orge et de seigle ? Le biome est froid (moyenne
/// annuelle sous 8 °C, ou prairie d'altitude, bosquet enneigé, collines venteuses) ; une rivière prend
/// la température des terres voisines, cherchées à 16 et 32 blocs ; une grotte n'en donne pas.
pub fn froid_pour_les_graines(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    use crate::domaine::cultures::{BiomeDesGraines, biome_des_graines};
    let juger = |p: [i32; 3]| {
        let b = level.biome_at(host, p)?;
        Some(biome_des_graines(&b, moyenne_du_biome(host, level, &b)))
    };
    match juger(pos) {
        Some(BiomeDesGraines::Froid) => true,
        Some(BiomeDesGraines::CommeSesVoisins) => [16, 32]
            .iter()
            .flat_map(|d| [[*d, 0], [-*d, 0], [0, *d], [0, -*d]])
            .find_map(|[dx, dz]| match juger([pos[0] + dx, pos[1], pos[2] + dz]) {
                Some(BiomeDesGraines::CommeSesVoisins) | None => None,
                Some(v) => Some(v == BiomeDesGraines::Froid),
            })
            .unwrap_or(false),
        _ => false,
    }
}

/// Moyenne annuelle d'un biome (°C), comme le climat la compte, réglages compris : pour dire si
/// son herbe donne des graines d'orge et de seigle (lot D).
pub fn moyenne_du_biome(host: &dyn Host, level: LevelRef, biome: &str) -> f32 {
    let (t_vanilla, _) = proprietes(host, level, biome);
    let famille = famille_du_biome(biome, t_vanilla);
    crate::domaine::climat::temperature_biome(biome, famille, t_vanilla, &crate::jeu::etat::reglages())
}

/// Climat de la colonne : biome au point, température lissée sur un rayon de deux chunks.
pub fn climat(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<ClimatChunk> {
    climat_lu(host, level, pos).map(|(c, _)| c)
}

/// Le climat de la colonne, seulement si les cinq biomes du lissage ont été lus : un climat lu au
/// bord des chunks chargés, moyenné sur moins de voisins, ne se garde pas en cache (revue S11).
pub fn climat_complet(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<ClimatChunk> {
    climat_lu(host, level, pos).filter(|(_, complet)| *complet).map(|(c, _)| c)
}

fn climat_lu(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(ClimatChunk, bool)> {
    let biome = level.biome_at(host, pos)?;
    let mut complet = true;
    let mut t = 0.0;
    let mut h = 0.0;
    let mut n = 0.0;
    let mut echantillons: Vec<(String, f32, f32, f32)> = Vec::with_capacity(5);
    for (dx, dz, poids) in [
        (0, 0, 2.0),
        (32, 0, 1.0),
        (-32, 0, 1.0),
        (0, 32, 1.0),
        (0, -32, 1.0),
    ] {
        let p = [pos[0] + dx, pos[1], pos[2] + dz];
        let b = if dx == 0 && dz == 0 {
            Some(biome.clone())
        } else {
            level.biome_at(host, p)
        };
        complet &= b.is_some();
        if let Some(b) = b {
            let (tv, hv) = proprietes(host, level, &b);
            t += tv * poids;
            h += hv * poids;
            n += poids;
            echantillons.push((b, tv, hv, poids));
        }
    }
    let (t_vanilla, humidite) = if n > 0.0 {
        (t / n, h / n)
    } else {
        proprietes(host, level, &biome)
    };
    // Moyenne, saisons et écart du jour de chaque biome voisin, puis moyennés : une lisière ne
    // fait pas sauter la température. Une rivière ou une plage a l'air et la famille des terres
    // voisines (`climat::profil_du_lieu`, `climat::famille_du_lieu` ; décision de Kolann du
    // 16/12/2026, « air du désert »).
    let r = etat::reglages();
    let lus: Vec<(&str, f32, f32, f32)> = echantillons.iter().map(|(b, tv, hv, p)| (b.as_str(), *tv, *hv, *p)).collect();
    let profil = crate::domaine::climat::profil_du_lieu(&lus, t_vanilla, &r)
        .unwrap_or_else(|| Profil::du_biome(&biome, t_vanilla, humidite, t_vanilla, &r));
    let voisins: Vec<(crate::domaine::saisons::Famille, f32)> =
        echantillons.iter().map(|(b, tv, _, p)| (famille_du_biome(b, *tv), *p)).collect();
    let famille = crate::domaine::climat::famille_du_lieu(&biome, famille_du_biome(&biome, t_vanilla), &voisins);
    Some((
        ClimatChunk {
            biome,
            t_vanilla,
            humidite,
            famille,
            profil,
        },
        complet,
    ))
}

fn cle_climat(dimension: &str, pos: [i32; 3]) -> (String, i32, i32, i32) {
    (
        dimension.to_string(),
        pos[0] >> 4,
        etat::section(pos[1]),
        pos[2] >> 4,
    )
}

/// Garde le climat d'un chunk et d'une tranche de hauteur pour les hooks de cultures. Au-delà de
/// 100 000 entrées (un joueur qui parcourt des milliers de chunks), les chunks les plus loin de
/// celui-ci partent ; ceux des joueurs actifs restent (G-C11, risque R13).
pub fn retenir_climat(dimension: &str, pos: [i32; 3], c: &ClimatChunk) {
    let mut m = etat::verrou(&PARTAGE.climats);
    if m.len() > 100_000 {
        let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
        m.retain(|(d, x, _, z), _| d == dimension && (x - cx).abs().max((z - cz).abs()) <= 64);
        if m.len() > 100_000 {
            m.clear();
        }
    }
    m.insert(cle_climat(dimension, pos), c.clone());
}

pub fn climat_retenu(dimension: &str, pos: [i32; 3]) -> Option<ClimatChunk> {
    etat::verrou(&PARTAGE.climats)
        .get(&cle_climat(dimension, pos))
        .cloned()
}

/// Relève le climat des 3 × 3 chunks autour d'un joueur, pour que les cultures voisines aient le
/// leur (un champ où le joueur n'a pas posé le pied compris).
pub fn retenir_climat_autour(host: &dyn Host, level: LevelRef, dimension: &str, pos: [i32; 3]) {
    for dx in -1..=1 {
        for dz in -1..=1 {
            let centre = [
                ((pos[0] >> 4) + dx) * 16 + 8,
                pos[1],
                ((pos[2] >> 4) + dz) * 16 + 8,
            ];
            if climat_retenu(dimension, centre).is_none()
                && let Some(c) = climat_complet(host, level, centre)
            {
                retenir_climat(dimension, centre, &c);
            }
        }
    }
}

/// Plus de 6 blocs pleins au-dessus, sans ciel : sous terre.
pub fn sous_terre(host: &dyn Host, level: LevelRef, pos: [i32; 3], ciel: bool) -> bool {
    terrain_au_dessus(host, level, pos, ciel) > 6
}

/// Blocs pleins au-dessus du point, jusqu'à 12 (0 sous le ciel).
fn terrain_au_dessus(host: &dyn Host, level: LevelRef, pos: [i32; 3], ciel: bool) -> u32 {
    if ciel {
        return 0;
    }
    let mut pleins = 0;
    for dy in 1..=24 {
        if let Some(i) = bloc_a(host, level, [pos[0], pos[1].saturating_add(dy), pos[2]])
            && !i.passable
        {
            pleins += 1;
            if pleins >= 12 {
                break;
            }
        }
    }
    pleins
}

/// La profondeur, de 0 à 1 : 2 blocs pleins au-dessus ne changent rien, 12 font une cave (O7).
pub fn profondeur(pleins: u32) -> f32 {
    ((pleins as f32 - 2.0) / 10.0).clamp(0.0, 1.0)
}

/// Environnement d'un point. `heure` : heure solaire, 0 à 24, 6 h au lever ; `ciel` : le ciel du
/// jour (`ContexteMonde::ciel`) ; `date` et `r` : ceux des règles, pour la pluie du lieu
/// (`meteo::pleut_ici`).
#[allow(clippy::too_many_arguments)]
pub fn environnement(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    heure: f32,
    ciel: crate::domaine::jour::CielDuJour,
    climat: &ClimatChunk,
    date: &crate::domaine::saisons::Date,
    r: &crate::domaine::reglages::Reglages,
) -> Environnement {
    let ciel_visible = level.can_see_sky(host, pos).unwrap_or(false);
    let precipitation_biome = level
        .biome_properties(host, &climat.biome)
        .map(|p| p.has_precipitation)
        .unwrap_or(true);
    // La pluie du lieu : celle du jeu, ou celle des heures sous les tropiques (une seule règle).
    // Comme celle du jeu, elle vaut pour le lieu, ciel visible ou non.
    let pleut_jeu = level.is_raining(host).unwrap_or(false) && precipitation_biome;
    let globale = crate::domaine::meteo::Precipitation {
        pluie: pleut_jeu,
        orage: pleut_jeu && level.is_thundering(host).unwrap_or(false),
    };
    let horloge = ciel.heure_horloge_solaire(heure);
    let ici = crate::domaine::meteo::pleut_ici(climat.famille, date, horloge, globale, true, r);
    let pleut = ici.pluie;
    let pleins = terrain_au_dessus(host, level, pos, ciel_visible);
    Environnement {
        biome: climat.biome.clone(),
        profil: climat.profil,
        t_vanilla: climat.t_vanilla,
        humidite: climat.humidite,
        famille: climat.famille,
        y: pos[1] as f64,
        heure,
        ciel,
        ciel_visible,
        sous_terre: pleins > 6,
        profondeur: profondeur(pleins),
        precipitation: pleut,
        orage: ici.orage,
        precipitation_froide: climat::precipitation_de_biome_froid(pleut, climat.t_vanilla),
    }
}

/// La température de l'air en `pos` et son biome, d'après le climat retenu de la colonne : l'air
/// d'une pièce close que la chaleur simule déjà (serre, étable, un joueur à côté) compte (O9). `None` :
/// climat de la colonne inconnu (aucun joueur passé près d'ici depuis le démarrage), le jeu décide.
/// Lue par les cultures, la neige et la glace du jeu.
pub fn temperature_au_point(dimension: &str, pos: [i32; 3], lumiere_ciel: i32, pluie: bool) -> Option<(f32, String)> {
    temperature_au(&crate::jeu::serveur::moment(), dimension, pos, lumiere_ciel, pluie).map(|(t, env)| (t, env.biome))
}

/// `temperature_au_point` avec la date, la météo et les réglages déjà lus (un balayage les lit une
/// fois par tic, revue S4). Rend aussi l'environnement du point : sa pluie est celle de la règle
/// (`meteo::pleut_ici`, à l'heure d'horloge sous les tropiques), que la neige du sol lit comme l'air
/// (lot « amplitudes », revue C). `pluie` : la pluie du jeu sur le point.
pub fn temperature_au(
    m: &crate::jeu::serveur::Moment,
    dimension: &str,
    pos: [i32; 3],
    lumiere_ciel: i32,
    pluie: bool,
) -> Option<(f32, Environnement)> {
    let env = crate::jeu::serveur::environnement_au(m, dimension, pos, lumiere_ciel, pluie)?;
    let t = crate::jeu::thermique::piece_suivie(dimension, pos)
        .unwrap_or_else(|| climat::ambiante(&env, &m.date, &m.meteo, &m.reglages));
    Some((t, env))
}

/// Effet et portée d'une source de chaleur ou de froid connue, pour l'ancien calcul des abris. La
/// table est celle de la simulation (`thermique::bloc_du_nom`) : une seule règle pour les deux
/// modèles (risque R19, lot C). La glace ne rafraîchit que s'il fait plus de 1 °C.
pub fn source(info: &InfoBloc, t_amb: f32) -> Option<(f32, f32)> {
    let nom = thermique::nom_de_table(&info.nom);
    let b = thermique::bloc_du_nom(nom, info.passable, info.allume, info.bougies);
    let (effet, portee) = b.rayonnement?;
    let glace = b.famille == Some(thermique::Famille::Glace);
    (!glace || t_amb > 1.0).then_some((effet, portee))
}

/// Sources de chaleur dans un rayon de 6 blocs, et si un feu est à 3 blocs (séchage).
pub fn sources_autour(
    host: &dyn Host,
    level: LevelRef,
    centre: [i32; 3],
    t_amb: f32,
) -> (Vec<SourceVue>, bool) {
    let mut v = Vec::new();
    let mut feu_proche = false;
    let mut candidates: Vec<([i32; 3], f32, f32, f32)> = Vec::new();
    for dx in -6..=6 {
        for dy in -3..=4 {
            for dz in -6..=6 {
                let p = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                let Some(i) = bloc_a(host, level, p) else {
                    continue;
                };
                if i.air {
                    continue;
                }
                if let Some((effet, portee)) = source(&i, t_amb) {
                    let distance = ((dx * dx + dy * dy + dz * dz) as f32).sqrt();
                    // Hors de portée, une source ne compte pas : pas de rayon à lancer (G-C3).
                    if distance < portee {
                        candidates.push((p, effet, portee, distance));
                    }
                }
            }
        }
    }
    // Les plus proches d'abord, et au plus RAYONS_MAX rayons : près d'un lac de lave, seules les
    // sources proches comptent, et chaque sorte ne garde que la meilleure (G-C3).
    const RAYONS_MAX: usize = 24;
    candidates.sort_by(|a, b| a.3.total_cmp(&b.3));
    for (p, effet, portee, distance) in candidates.into_iter().take(RAYONS_MAX) {
        let blocs_interposes = blocs_entre(host, level, p, centre);
        if effet > 4.0 && distance <= 3.0 && blocs_interposes == 0 {
            feu_proche = true;
        }
        v.push(SourceVue {
            effet,
            portee,
            distance,
            blocs_interposes,
        });
    }
    (v, feu_proche)
}

/// Blocs pleins sur le segment source → joueur, source exclue, comptés jusqu'à 3 : le four du voisin,
/// de l'autre côté d'un mur, chauffe moins que celui de la pièce.
fn blocs_entre(host: &dyn Host, level: LevelRef, source: [i32; 3], joueur: [i32; 3]) -> u32 {
    let d = [
        joueur[0] - source[0],
        joueur[1] - source[1],
        joueur[2] - source[2],
    ];
    let pas = d.iter().map(|c| c.abs()).max().unwrap_or(0) * 2;
    let mut precedent = source;
    let mut pleins = 0;
    for k in 1..pas {
        let f = k as f32 / pas as f32;
        let p = [0, 1, 2].map(|a| (source[a] as f32 + 0.5 + d[a] as f32 * f).floor() as i32);
        if p == precedent || p == joueur {
            continue;
        }
        precedent = p;
        if bloc_a(host, level, p).is_some_and(|b| !b.passable) {
            pleins += 1;
            if pleins >= 3 {
                break;
            }
        }
    }
    pleins
}
/// Pièces d'armure portées par une entité vivante, avec ce qui y est cousu (lot A2).
pub fn pieces_portees(host: &dyn Host, living: mod_api::LivingRef) -> Vec<Piece> {
    [
        EquipmentSlot::Head,
        EquipmentSlot::Chest,
        EquipmentSlot::Legs,
        EquipmentSlot::Feet,
    ]
    .into_iter()
    .filter_map(|s| living.equipment(host, s))
    .filter_map(|stack| crate::jeu::vetements::piece_portee(&stack.item().id(host), &stack))
    .collect()
}

/// Lumière du ciel sur un bloc.
pub fn lumiere_ciel(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    level.brightness(host, LightLayer::Sky, pos).unwrap_or(15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_neige_mince_et_les_feuilles_mortes_laissent_passer_l_air() {
        assert!(neige_mince("snow", "layers=1"));
        assert!(neige_mince("snow", "layers=4"));
        assert!(!neige_mince("snow", "layers=5"), "plus épaisse, elle fait paroi");
        assert!(!neige_mince("snow", ""));
        assert!(!neige_mince("snow_block", "layers=1"));
        assert!(laisse_passer_l_air("leaf_litter"));
        assert!(!laisse_passer_l_air("snow_block"));
    }

    #[test]
    fn un_tonneau_ouvert_reste_plein_dans_info_et_passable() {
        // Contre-revue FR-M2 : `minecraft:barrel[open=true]` reste un cube plein, contrairement à une porte ouverte.
        let tonneau = info_de_texte("minecraft:barrel[facing=up,open=true]");
        assert!(!tonneau.ouvert);
        assert!(!tonneau.passable);
        assert!(!est_passable("barrel", true, ""));

        let porte = info_de_texte("minecraft:oak_door[facing=north,open=true]");
        assert!(porte.ouvert);
        assert!(porte.passable);
        assert!(est_passable("oak_door", true, ""));

        let trappe = info_de_texte("minecraft:oak_trapdoor[open=true]");
        assert!(trappe.ouvert && trappe.passable);
        assert!(est_passable("oak_trapdoor", true, ""));
    }
}
