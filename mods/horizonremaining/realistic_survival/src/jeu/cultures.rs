//! Cultures : pousse, gel, chaleur et caves (§10 A de la conception).
//!
//! Le jeu demande au mod, à chaque tentative de pousse d'une culture, s'il la laisse pousser
//! (`crop_grow_pre`). Ce hook peut refuser mais pas écrire de bloc : une culture qui recule ou meurt
//! est mise dans une file, que le tic du niveau applique ensuite (ADR 0001, risque R9).
//!
//! Lot D (15/12/2026) : la culture tuée laisse une culture morte ; le paillage (la paille posée sur
//! la terre labourée la change en terre paillée), le voile d'hivernage (posé dans le bloc au-dessus
//! de la culture) et l'ombrière (à plat, jusqu'à 3 blocs au-dessus) sont lus à chaque pousse.
//!
//! Revue du lot D : une culture mûre, que le jeu ne fait plus tiquer, est sondée autour des joueurs
//! (`sonder_les_mures`) ; la mort d'un champ est annoncée aux joueurs proches, avec sa cause.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use mod_api::{
    BlockState, BlockUpdateFlags, Flow, Hand, Holder, ItemStack, LevelDimension, LevelHost, LevelRandomHost,
    LevelRef, LevelWriteHost, LightLayer, LivingRef, PlayerRef, ServerHost, Text, TriState,
};

use crate::domaine::cultures::{
    Cause, HAUTEUR_OMBRIERE, Plage, Situation, Verdict, cause, chaleur_mortelle, gel_menace, gel_protege, mure_meurt,
    plage, poudre_d_os_permise, verdict, vitesse_situee,
};
use crate::domaine::meteo::Hasard;
use crate::jeu::bouilloire::{etat_texte, poser, proprietes};
use crate::jeu::eau::{dire, ecrire, son};
use crate::jeu::etat::{CULTURES, MAX_CULTURES_PAR_CHUNK};
use crate::jeu::file::FileParDimension;
use crate::jeu::lecture::est_air;
// La température de l'air au point : une seule règle, dans `lecture` (revue F8 du lot « sol »).
use crate::jeu::lecture::temperature_au_point as temperature;

/// Ce qui doit arriver à une culture, appliqué au tic suivant.
#[derive(Clone, Copy, Debug)]
enum Changement {
    Etat(BlockState),
    /// Elle meurt, de `cause`, à `t` °C, son seuil étant `seuil`.
    Mort { cause: Cause, t: f32, seuil: f32 },
    /// Mûre, le gel la menace : les joueurs proches sont prévenus (le bloc ne change pas).
    Alerte { t: f32, seuil: f32 },
}

/// Les changements de culture attendus : position, état d'avant, changement.
static FILE: FileParDimension<([i32; 3], BlockState, Changement)> = FileParDimension::new(4096);
/// Les positions dont une culture est partie (eau, piston, récolte d'un villageois) : leur date
/// « sans ciel » est effacée au tic du niveau (revue S5).
static PARTIES: FileParDimension<[i32; 3]> = FileParDimension::new(4096);

pub fn nom_dimension(d: LevelDimension) -> String {
    d.key().to_string()
}

/// Le nom du bloc en `pos`, `None` pour de l'air ou un bloc non chargé : le seul lecteur de nom de
/// bloc des cultures (revue F9).
fn nom_en(level: &dyn LevelHost, pos: [i32; 3]) -> Option<&str> {
    level.block_state(pos).and_then(|s| level.state_block(s)).filter(|n| !est_air(n))
}

fn decale(pos: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// Ce que la culture a autour d'elle. `est(p, nom)` : le bloc en `p` est-il `nom` ? `humide(p)` :
/// la terre en `p` est-elle au plus humide ? `t` : la température, pour ne chercher l'ombrière que
/// quand il fait plus chaud que l'optimum (revue S9).
fn situation(
    est: &dyn Fn([i32; 3], &str) -> bool,
    humide: bool,
    pos: [i32; 3],
    pl: &Plage,
    t: f32,
    jours_sans_ciel: f32,
) -> Situation {
    let ombriere = t > pl.optimum_haut && (1..=HAUTEUR_OMBRIERE).any(|dy| est(decale(pos, [0, dy, 0]), OMBRIERE));
    Situation {
        irriguee: humide,
        paillage: est(decale(pos, [0, -1, 0]), PAILLAGE),
        voile: est(decale(pos, [0, 1, 0]), VOILE),
        ombriere,
        jours_sans_ciel,
    }
}

/// La règle des caves ne vaut que sous un ciel : dans le Nether et l'End, la lumière du ciel vaut
/// toujours 0, et une culture ne meurt pas de ne pas le voir (revue S11).
fn dimension_a_ciel(dimension: &str) -> bool {
    dimension == crate::jeu::lecture::OVERWORLD
}

fn module_actif() -> bool {
    crate::jeu::etat::reglages().modules.cultures
}

/// Une tentative de pousse : `False` la refuse, `Default` laisse le jeu décider.
pub fn pousse(
    level: &mut dyn LevelRandomHost,
    dimension: &str,
    pos: [i32; 3],
    state: BlockState,
    game_time: i64,
) -> TriState {
    let Some(nom) = level.state_block(state).map(str::to_string) else {
        return TriState::Default;
    };
    let Some(pl) = plage(&nom) else {
        return TriState::Default;
    };
    if !module_actif() {
        return TriState::Default;
    }
    let lumiere_ciel = level.brightness(LightLayer::Sky, pos);
    let pluie = level.is_raining_at(decale(pos, [0, 1, 0]));
    let Some((t, biome)) = temperature(dimension, pos, lumiere_ciel, pluie) else {
        return TriState::Default;
    };

    // Jours passés sans lumière du ciel, gardés par chunk. La table n'est lue que dans le noir, et une
    // fois sur huit au jour pour effacer une date restée (revue S9).
    let mut h = Hasard::new(
        (game_time as u64) ^ ((pos[0] as u64) << 40) ^ ((pos[1] as u64 & 0xFFFF) << 24) ^ (pos[2] as u64),
    );
    let chunk = Holder::Chunk([pos[0] >> 4, pos[2] >> 4]);
    let mut jours_sans_ciel = 0.0;
    let noir = lumiere_ciel == 0 && dimension_a_ciel(dimension);
    // `get_existing` : un chunk sans culture dans le noir ne reçoit pas de table vide (P5-D-m3).
    if !pl.cave
        && (noir || h.fraction() < 0.125)
        && let Ok(existante) = CULTURES.get_existing(level.attachments(), chunk)
        && (noir || existante.is_some())
        // Une table d'une version plus récente du mod : cette version n'y note rien.
        && existante.as_ref().is_none_or(|c| c.inconnu.is_none())
    {
        let mut c = existante.unwrap_or_default();
        let avant = c.depuis.get(&pos).copied();
        if noir {
            if avant.is_none() && c.depuis.len() < MAX_CULTURES_PAR_CHUNK {
                c.depuis.insert(pos, game_time);
                let _ = CULTURES.set(level.attachments(), chunk, c);
            }
            let debut = avant.unwrap_or(game_time);
            jours_sans_ciel = game_time.saturating_sub(debut).max(0) as f32 / 24_000.0;
        } else if avant.is_some() {
            c.depuis.remove(&pos);
            let _ = CULTURES.set(level.attachments(), chunk, c);
        }
    }

    let humide = level
        .block_state(decale(pos, [0, -1, 0]))
        .and_then(|s| level.state_property(s, "moisture"))
        .is_some_and(|m| m == "7");
    let est = |p: [i32; 3], n: &str| nom_en(&*level, p) == Some(n);
    let s = situation(&est, humide, pos, &pl, t, jours_sans_ciel);
    match verdict(&pl, t, &s, h.fraction()) {
        Verdict::Pousse => {
            // Moins de 1 : une tentative sur (1 − v) est refusée. Plus de 1 (biome favorable, orge) :
            // une tentative de plus sur (v − 1) pousse tout de suite.
            let v = vitesse_situee(&pl, t, &biome, &s);
            let tirage = h.fraction();
            if v < 1.0 && tirage >= v {
                TriState::False
            } else if v > 1.0 && tirage < v - 1.0 {
                TriState::True
            } else {
                TriState::Default
            }
        }
        Verdict::Arret => TriState::False,
        // Canne à sucre, cactus, bambou, varech : leur « age » est un compteur de pousse, pas un
        // stade ; on arrête leur pousse sans les tuer (un buisson mort ferait tomber la tige).
        Verdict::Recule | Verdict::Meurt if sans_stade(&nom) => TriState::False,
        Verdict::Recule => {
            let age = level.state_property(state, "age").and_then(|a| a.parse::<i32>().ok());
            match age {
                Some(a) if a > 0 => {
                    if let Some(plus_jeune) = level.state_with_property(state, "age", &(a - 1).to_string()) {
                        mettre_en_file(dimension, pos, state, Changement::Etat(plus_jeune));
                    }
                }
                Some(_) => mettre_en_file(dimension, pos, state, mort(&pl, t, &s)),
                // Une tige de citrouille attachée n'a pas de stade : elle s'arrête (revue F, tests).
                None => {}
            }
            TriState::False
        }
        Verdict::Meurt => {
            mettre_en_file(dimension, pos, state, mort(&pl, t, &s));
            TriState::False
        }
    }
}

/// La mort d'une culture, avec sa cause et le seuil qu'elle a passé.
fn mort(pl: &Plage, t: f32, s: &Situation) -> Changement {
    let cause = cause(pl, t, s).unwrap_or(Cause::Ombre);
    let seuil = match cause {
        Cause::Gel => gel_protege(pl, s),
        Cause::Chaleur => chaleur_mortelle(pl, s).unwrap_or(t),
        Cause::Secheresse => 30.0,
        Cause::Ombre => 7.0,
    };
    Changement::Mort { cause, t, seuil }
}

/// Plantes dont la propriété `age` compte la pousse au lieu de dire un stade.
fn sans_stade(nom: &str) -> bool {
    matches!(
        nom.rsplit(':').next().unwrap_or_default(),
        "sugar_cane" | "cactus" | "bamboo" | "kelp" | "twisting_vines" | "weeping_vines" | "cave_vines"
    )
}

/// L'âge mûr des cultures à stades, que le jeu ne fait plus tiquer une fois mûres (le blé mûr ne
/// tique plus : `isRandomlyTicking`, relevé en jeu le 15/12/2026). Les tiges de citrouille et de
/// melon y sont aussi (P5-D-m2) : à leur âge mûr, elles tiquent pour donner leur fruit, sans que
/// le mod soit sûr d'en entendre la tentative.
pub fn age_mur(culture: &str) -> Option<u8> {
    Some(match culture {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" | "realistic_survival:flax" | ORGE | SEIGLE => 7,
        "minecraft:pumpkin_stem" | "minecraft:melon_stem" => 7,
        "minecraft:beetroots" | "minecraft:sweet_berry_bush" => 3,
        "minecraft:cocoa" => 2,
        _ => return None,
    })
}

/// Les tiges attachées à leur fruit : elles n'ont pas d'âge et ne tiquent jamais ; le mod les
/// sonde comme des cultures mûres (P5-D-m2).
const TIGES_ATTACHEES: [&str; 2] = ["minecraft:attached_pumpkin_stem", "minecraft:attached_melon_stem"];

/// Le bloc (`nom`, état complet `texte`) est-il une culture mûre que le jeu ne fait plus tiquer ?
fn mure_sans_tic(nom: &str, texte: &str) -> bool {
    if TIGES_ATTACHEES.contains(&nom) {
        return true;
    }
    age_mur(nom).is_some_and(|mur| proprietes(texte).get("age").and_then(|a| a.parse::<u8>().ok()) == Some(mur))
}

/// Sondes des cultures mûres par joueur et par seconde, dans un carré de 2 × `RAYON_SONDE` blocs
/// et sur 13 hauteurs autour de lui : chaque bloc est vu toutes les 3 à 4 minutes, quatre fois par
/// nuit de jeu environ.
const SONDES_PAR_SECONDE: usize = 256;
const RAYON_SONDE: i32 = 32;

/// Les cultures mûres ne tiquent plus : le mod les sonde autour des joueurs, une fois par seconde
/// (comme des tics aléatoires). Sous leur gel ou au-dessus de leur chaleur, elles meurent une fois
/// sur quatre ; à 2 °C de leur gel, les joueurs proches sont prévenus (arbitrage de la revue du
/// lot D, F3 et E2).
pub fn sonder_les_mures(host: &mut dyn ServerHost, ici: LevelRef, game_time: i64) {
    if game_time % 20 != 0 || !module_actif() {
        return;
    }
    let dimension = ici.dimension().id(host).map(|d| d.to_string()).unwrap_or_default();
    let joueurs = ici.online_players(host).unwrap_or_default();
    for j in joueurs {
        let Some(p) = j.entity().position(host) else { continue };
        let centre = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
        let mut h = Hasard::new((game_time as u64) ^ (j.uuid() as u64));
        for _ in 0..SONDES_PAR_SECONDE {
            let pos = [
                centre[0] + (h.fraction() * (2 * RAYON_SONDE + 1) as f32) as i32 - RAYON_SONDE,
                centre[1] + (h.fraction() * 13.0) as i32 - 6,
                centre[2] + (h.fraction() * (2 * RAYON_SONDE + 1) as f32) as i32 - RAYON_SONDE,
            ];
            let Some(state) = ici.block_state(host, pos) else { continue };
            let Some(texte) = host.block_state_string(state) else { continue };
            let nom = texte.split('[').next().unwrap_or_default();
            if !mure_sans_tic(nom, &texte) {
                continue;
            }
            juger_la_mure(host, ici, &dimension, pos, state, nom, h.fraction());
        }
    }
}

fn juger_la_mure(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    pos: [i32; 3],
    state: BlockState,
    nom: &str,
    tirage: f32,
) {
    let Some(pl) = plage(nom) else { return };
    let lumiere_ciel = level.brightness(host, LightLayer::Sky, pos).unwrap_or(15);
    let pluie = level.is_raining_at(host, decale(pos, [0, 1, 0])).unwrap_or(false);
    let Some((t, _)) = temperature(dimension, pos, lumiere_ciel, pluie) else { return };
    let humide = etat_texte(host, level, decale(pos, [0, -1, 0]))
        .is_some_and(|e| proprietes(&e).get("moisture") == Some(&"7"));
    let est = |p: [i32; 3], n: &str| nom_ici(host, level, p).as_deref() == Some(n);
    let s = situation(&est, humide, pos, &pl, t, 0.0);
    if mure_meurt(&pl, t, &s, tirage).is_some() {
        mettre_en_file(dimension, pos, state, mort(&pl, t, &s));
    } else if alerte_de_gel(&pl, t, &s) {
        mettre_en_file(dimension, pos, state, Changement::Alerte { t, seuil: gel_protege(&pl, &s) });
    }
}

/// Le gel menace-t-il, sans être déjà là ? Sous le seuil, la culture qui a survécu au tirage n'est
/// pas « en vue » du gel : elle y est, et l'alerte se tait (P5-D-m2).
fn alerte_de_gel(pl: &Plage, t: f32, s: &Situation) -> bool {
    t >= gel_protege(pl, s) && gel_menace(pl, t, s)
}

/// Un bloc a été cassé : s'il avait une date « sans ciel », elle part avec lui (une culture replantée
/// au même endroit repart de zéro).
pub fn oublier(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let chunk = Holder::Chunk([pos[0] >> 4, pos[2] >> 4]);
    if let Ok(Some(mut c)) = CULTURES.get_existing(host.attachments(), chunk)
        && c.depuis.remove(&pos).is_some()
    {
        let _ = CULTURES.set(host.attachments(), chunk, c);
    }
}

/// Hook `block_changed` : une culture suivie a quitté sa place (eau, piston, explosion, villageois).
/// Le hook ne peut pas écrire : la position attend le tic du niveau (revue S5).
pub fn bloc_change(level: &dyn LevelHost, dimension: LevelDimension, pos: [i32; 3], old: BlockState, new: BlockState) {
    let Some(avant) = level.state_block(old) else { return };
    if plage(avant).is_some_and(|p| !p.cave) && level.state_block(new) != Some(avant) {
        PARTIES.pousser(&nom_dimension(dimension), pos);
    }
}

fn mettre_en_file(dimension: &str, pos: [i32; 3], avant: BlockState, c: Changement) {
    FILE.pousser(dimension, (pos, avant, c));
}

/// Les annonces déjà faites : (dimension, chunk, sorte) → jour. Une par champ et par nuit (revue E1).
static ANNONCES: Mutex<Option<HashMap<CleAnnonce, i64>>> = Mutex::new(None);

/// Une annonce : dimension, chunk, sorte (clé du message).
type CleAnnonce = (String, [i32; 2], &'static str);
/// Le bilan d'un tic, par chunk, sorte et culture : température, seuil, position.
type Bilan = HashMap<([i32; 2], &'static str, String), (f32, f32, [i32; 3])>;

/// Faut-il annoncer `sorte` pour ce chunk aujourd'hui ? Note l'annonce si oui.
fn annoncer_une_fois(dimension: &str, chunk: [i32; 2], sorte: &'static str, jour: i64) -> bool {
    let mut garde = crate::jeu::etat::verrou(&ANNONCES);
    let table = garde.get_or_insert_with(HashMap::new);
    if table.len() > 4096 {
        table.clear();
    }
    let cle = (dimension.to_string(), chunk, sorte);
    if table.get(&cle) == Some(&jour) {
        return false;
    }
    table.insert(cle, jour);
    true
}

/// Le nom d'un bloc, traduit.
fn nom_traduit(bloc: &str) -> Text {
    Text::translate(format!("block.{}", bloc.replace(':', ".")), vec![])
}

fn degres(t: f32) -> Text {
    Text::literal(crate::jeu::format::decimal(t, 0))
}

/// Applique la part de la file qui vise `ici`, la dimension en cours de tick : seulement si le bloc
/// n'a pas changé entre-temps. Les pièces jointes de chunk se lisent dans la dimension du tick, donc
/// une culture morte dans l'Overworld n'est oubliée qu'au tick de l'Overworld (P2-M1).
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    for pos in PARTIES.prendre_pour(host, ici) {
        oublier(host, pos);
    }
    let a_faire = FILE.prendre_pour(host, ici);
    if a_faire.is_empty() {
        return;
    }
    let dimension = ici.dimension().id(host).map(|d| d.to_string()).unwrap_or_default();
    // Le jour du calendrier : une nuit dormie ouvre un nouveau jour d'annonces (P5-D-m3).
    let jour = crate::jeu::etat::monde().jour();
    // Les morts et les alertes de ce tic, par chunk, sorte et culture : (nombre, t, seuil, position).
    let mut bilan: Bilan = HashMap::new();
    for (pos, avant, c) in a_faire {
        if ici.block_state(host, pos) != Some(avant) {
            continue;
        }
        let nom = host.block_state_string(avant).unwrap_or_default();
        let culture = nom.split('[').next().unwrap_or_default().to_string();
        let chunk = [pos[0] >> 4, pos[2] >> 4];
        let nouveau = match c {
            Changement::Etat(s) => Some(s),
            Changement::Alerte { t, seuil } => {
                bilan.entry((chunk, "gel_menace", culture)).or_insert((t, seuil, pos));
                None
            }
            Changement::Mort { cause, t, seuil } => {
                // La culture morte quitte le suivi : une graine replantée là repart de zéro (G-F6).
                oublier(host, pos);
                let sorte = match cause {
                    Cause::Gel => "mort_gel",
                    Cause::Chaleur => "mort_chaleur",
                    Cause::Secheresse => "mort_secheresse",
                    Cause::Ombre => "mort_ombre",
                };
                bilan.entry((chunk, sorte, culture.clone())).or_insert((t, seuil, pos));
                if remplacant(&culture) == CULTURE_MORTE {
                    // Morte au stade 0 : une paille une fois sur trois (revue S6).
                    let jeune = proprietes(&nom).get("age") == Some(&"0");
                    host.block_state_id(&format!("{CULTURE_MORTE}[jeune={jeune}]"))
                } else {
                    // Le cacao tombe en poussière : des éclats, sans butin (revue E14).
                    let _ = ici.destroy_block(host, pos, false, None, false);
                    None
                }
            }
        };
        if let Some(s) = nouveau {
            let _ = ici.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
    if bilan.is_empty() {
        return;
    }
    let joueurs = ici.online_players(host).unwrap_or_default();
    for ((chunk, sorte, culture), (t, seuil, pos)) in bilan {
        if !annoncer_une_fois(&dimension, chunk, sorte, jour) {
            continue;
        }
        let args = vec![nom_traduit(&culture), degres(t), degres(seuil)];
        for &j in &joueurs {
            let proche = j.entity().position(host).is_some_and(|p| {
                (p[0] - pos[0] as f64).powi(2) + (p[2] - pos[2] as f64).powi(2) < 48.0 * 48.0
            });
            if proche {
                // Dans la discussion : une mort de nuit se relit au matin (revue E1).
                ecrire(host, j, sorte, args.clone());
            }
        }
    }
}

/// Le serveur s'arrête : les changements en attente visaient ce monde-là (G-F3).
pub fn oublier_le_monde() {
    FILE.vider();
    PARTIES.vider();
    *crate::jeu::etat::verrou(&ANNONCES) = None;
}

// ---------------------------------------------------------------- lot D : blocs des champs

pub const ORGE: &str = "realistic_survival:barley";
pub const SEIGLE: &str = "realistic_survival:rye";
/// Ce que laisse une culture tuée par le gel, la chaleur, la sécheresse ou la cave : de la paille.
pub const CULTURE_MORTE: &str = "realistic_survival:dead_crop";
/// La terre labourée paillée (gabarit de la terre labourée du jeu).
pub const PAILLAGE: &str = "realistic_survival:mulch";
pub const VOILE: &str = "realistic_survival:winter_fleece";
pub const OMBRIERE: &str = "realistic_survival:shade_cloth";
pub const PAILLE: &str = "realistic_survival:straw";
const TERRE_LABOUREE: &str = "minecraft:farmland";
/// Une ombrière cherche un appui à 8 blocs au plus, de toile en toile (revue F4, S7).
pub const PORTEE_OMBRIERE: i32 = 8;
/// Une culture morte tombe en poussière en 3 jours environ : 4 étapes (`fane` 0 à 3, puis de
/// l'air), une chance sur 13 par tic aléatoire, qui vient toutes les 68 s en moyenne.
pub const CHANCE_FANER: f32 = 4.0 / 53.0;

/// Le bloc qui prend la place d'une culture morte : la culture morte, sur sa terre ; une fève de
/// cacao, accrochée à son tronc sans terre dessous, tombe sans rien laisser.
pub fn remplacant(culture: &str) -> &'static str {
    if culture == "minecraft:cocoa" { "minecraft:air" } else { CULTURE_MORTE }
}

/// Une culture des champs, qui tient sur la terre paillée comme sur la terre labourée.
pub fn culture_des_champs(nom: &str) -> bool {
    plage(nom).is_some_and(|p| p.terre_labouree)
}

/// Ce que porte aussi la terre paillée : les fruits des tiges (revue E5).
fn fruit_de_tige(nom: &str) -> bool {
    matches!(nom, "minecraft:pumpkin" | "minecraft:melon")
}

/// Ce qui porte un voile d'hivernage : une culture des champs, des baies, ou une culture morte (pour
/// que le voile ne tombe pas à la mort de sa culture). Ni cactus, ni canne, ni cacao (revue F8).
pub fn porte_un_voile(dessous: &str) -> bool {
    dessous == CULTURE_MORTE || dessous == "minecraft:sweet_berry_bush" || culture_des_champs(dessous)
}

/// Ce qu'est un bloc pour une ombrière.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// De l'air, ou un bloc non chargé.
    Vide,
    /// Une autre ombrière.
    Toile,
    /// Une plante, un voile : pas un appui.
    Plante,
    /// Piquet, clôture, mur, sol : un appui.
    Appui,
}

/// Ce qu'est le bloc `nom` (`None` : air ou non chargé) pour une ombrière.
pub fn classer(nom: Option<&str>) -> Case {
    match nom {
        None => Case::Vide,
        Some(OMBRIERE) => Case::Toile,
        Some(n) if n == CULTURE_MORTE || n == VOILE || plage(n).is_some() || n.ends_with("grass") || n.ends_with("fern") => {
            Case::Plante
        }
        Some(_) => Case::Appui,
    }
}

/// Une ombrière en `depart` tient-elle ? Jamais posée sur une autre ombrière. Sinon elle cherche, de
/// toile en toile (8 au plus), un appui réel : sous une toile, ou à côté d'elle (un mur, une
/// clôture). Une plante n'est pas un appui (revue F4, S7, E9).
pub fn ombriere_appuyee(depart: [i32; 3], case: &dyn Fn([i32; 3]) -> Case) -> bool {
    let dessous = |p: [i32; 3]| case(decale(p, [0, -1, 0]));
    if dessous(depart) == Case::Toile {
        return false;
    }
    let mut vues = HashSet::from([depart]);
    let mut a_voir = VecDeque::from([(depart, 0)]);
    while let Some((p, d)) = a_voir.pop_front() {
        if dessous(p) == Case::Appui {
            return true;
        }
        for c in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
            let v = decale(p, c);
            match case(v) {
                Case::Appui => return true,
                Case::Toile if d < PORTEE_OMBRIERE && vues.insert(v) => a_voir.push_back((v, d + 1)),
                _ => {}
            }
        }
    }
    false
}

/// La terre paillée porte les cultures des champs et les fruits des tiges, et compte comme une terre
/// humide pour la vitesse de pousse du jeu (revue F1).
pub struct SolPaille;

#[mod_api::horizon_part]
impl mod_api::BlockPart for SolPaille {
    fn can_sustain_plant(&self, level: &dyn LevelHost, event: &mut mod_api::CanSustainPlantEvent) -> Option<bool> {
        level.state_block(event.state).is_some_and(|n| culture_des_champs(n) || fruit_de_tige(n)).then_some(true)
    }

    fn is_fertile(&self, _level: &dyn LevelHost, event: &mut mod_api::IsFertileEvent) {
        event.fertile = true;
    }
}

/// La terre paillée garde son humidité (revue F1 : « le paillage garde l'humidité »).
pub fn garde_l_humidite(level: &dyn LevelHost, pos: [i32; 3], de: i32, vers: i32) -> bool {
    vers < de && nom_en(level, pos) == Some(PAILLAGE)
}

/// La culture morte tient sur la terre labourée et la terre paillée, en plus de la terre et du sable
/// du buisson mort qu'elle copie ; elle tombe en poussière en 3 jours environ (revue F7).
pub struct CultureMorte;

#[mod_api::horizon_part]
impl mod_api::BlockPart for CultureMorte {
    fn may_place_on(&self, level: &dyn LevelHost, event: &mut mod_api::MayPlaceOnEvent) -> Option<bool> {
        level.state_block(event.ground).is_some_and(|n| n == TERRE_LABOUREE || n == PAILLAGE).then_some(true)
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut mod_api::RandomTickEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let game_time = crate::jeu::etat::game_time();
        let mut h = Hasard::new((game_time as u64) ^ ((pos[0] as u64) << 36) ^ ((pos[2] as u64) << 8) ^ pos[1] as u64);
        if h.fraction() < CHANCE_FANER {
            let fane = level.state_property(event.state, "fane").and_then(|f| f.parse::<u8>().ok()).unwrap_or(0);
            match prochain_fane(fane) {
                Some(f) => {
                    let _ = level.set_block_property(pos, "fane", &f.to_string(), 3);
                }
                None => {
                    let _ = level.remove_block(pos, false);
                }
            }
        }
        Flow::Cancel
    }
}

/// L'étape suivante d'une culture morte qui se défait : `None`, elle n'est plus que poussière.
pub fn prochain_fane(fane: u8) -> Option<u8> {
    (fane < 3).then_some(fane + 1)
}

/// Le voile ne se pose que sur une culture, et tombe quand on la récolte.
pub struct VoileSurCulture;

#[mod_api::horizon_part]
impl mod_api::BlockPart for VoileSurCulture {
    fn can_survive(&self, level: &dyn LevelHost, event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        let p = event.pos;
        Some(nom_en(level, [p.x, p.y - 1, p.z]).is_some_and(porte_un_voile))
    }
}

/// L'ombrière tient sur un appui réel, cherché de toile en toile.
pub struct OmbriereTendue;

#[mod_api::horizon_part]
impl mod_api::BlockPart for OmbriereTendue {
    fn can_survive(&self, level: &dyn LevelHost, event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        let p = event.pos;
        Some(ombriere_appuyee([p.x, p.y, p.z], &|q| classer(nom_en(level, q))))
    }
}

/// Attache les règles des blocs du lot D.
pub fn retenir(registrar: &mut dyn mod_api::Registrar) {
    let k = registrar.block_key(PAILLAGE);
    registrar.block_part(k, SolPaille);
    let k = registrar.block_key(CULTURE_MORTE);
    registrar.block_part(k, CultureMorte);
    let k = registrar.block_key(VOILE);
    registrar.block_part(k, VoileSurCulture);
    let k = registrar.block_key(OMBRIERE);
    registrar.block_part(k, OmbriereTendue);
}

// ---------------------------------------------------------------- gestes

/// Le nom du bloc en `pos` côté serveur ou client (sans propriétés), `None` pour l'air.
fn nom_ici(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    etat_texte(host, level, pos)
        .map(|t| t.split('[').next().unwrap_or_default().to_string())
        .filter(|n| !est_air(n))
}

/// Ce que vise un clic de paille.
#[derive(Debug, PartialEq, Eq)]
enum Visee {
    /// Une terre labourée ou paillée : sa position et son état.
    Terre([i32; 3], String),
    /// De la terre à labourer d'abord.
    PasLabouree,
    /// Une plante que la terre paillée ne porterait pas (revue F6).
    PlanteRefusee,
    Rien,
}

/// La terre que vise un clic de paille : la terre labourée (ou déjà paillée) cliquée, ou celle qui
/// porte la culture cliquée. La plante au-dessus doit être une culture des champs.
fn terre_visee(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Visee {
    let est_terre = |t: &str| matches!(t.split('[').next(), Some(TERRE_LABOUREE | PAILLAGE));
    let Some(ici) = etat_texte(host, level, pos) else { return Visee::Rien };
    let nom = ici.split('[').next().unwrap_or_default().to_string();
    let (sol, etat) = if est_terre(&ici) {
        (pos, ici)
    } else if culture_des_champs(&nom) {
        let dessous = decale(pos, [0, -1, 0]);
        match etat_texte(host, level, dessous) {
            Some(s) if est_terre(&s) => (dessous, s),
            _ => return Visee::Rien,
        }
    } else if matches!(
        nom.as_str(),
        "minecraft:dirt" | "minecraft:grass_block" | "minecraft:coarse_dirt" | "minecraft:rooted_dirt" | "minecraft:dirt_path"
    ) {
        return Visee::PasLabouree;
    } else {
        return Visee::Rien;
    };
    match nom_ici(host, level, decale(sol, [0, 1, 0])) {
        Some(plante) if !culture_des_champs(&plante) => Visee::PlanteRefusee,
        _ => Visee::Terre(sol, etat),
    }
}

fn en_main(host: &dyn mod_api::Host, stack: Option<&ItemStack>, id: &str) -> bool {
    stack.is_some_and(|s| s.item().id(host) == id)
}

/// La direction horizontale du regard : l'axe le plus marqué.
fn direction_du_regard(v: [f64; 3]) -> [i32; 3] {
    if v[0].abs() > v[2].abs() { [v[0].signum() as i32, 0, 0] } else { [0, 0, v[2].signum() as i32] }
}

/// Côté client : les clics que le serveur traite seul s'arrêtent là (paille sur une terre labourée,
/// ombrière prolongée par le dessus). L'appelant a vérifié que le joueur peut construire (S10).
pub fn clic_client(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    face: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    if !module_actif() {
        return false;
    }
    (en_main(host, stack, PAILLE) && matches!(terre_visee(host, level, pos), Visee::Terre(..)))
        || (en_main(host, stack, OMBRIERE) && face == [0, 1, 0] && nom_ici(host, level, pos).as_deref() == Some(OMBRIERE))
}

/// Prend un objet de la main, sauf en créatif.
fn prendre_un(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, stack: Option<&ItemStack>) {
    if !player.is_creative(host).unwrap_or(false)
        && let Some(s) = stack
    {
        let _ = LivingRef::new(player.entity()).set_hand_item(host, main, s.clone().shrink(1));
    }
}

/// Clic droit sur un bloc, côté serveur : paillage, voile, ombrière, état d'une culture. Vrai si le
/// clic s'arrête là. Le droit de construire est vérifié par l'appelant.
pub fn clic(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    main: Hand,
    pos: [i32; 3],
    face: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    if !module_actif() || player.is_spectator(host).unwrap_or(false) {
        return false;
    }
    let Some(level) = player.level(host) else { return false };
    if en_main(host, stack, PAILLE) {
        return pailler(host, player, main, level, pos, stack);
    }
    // Un voile ou une ombrière en main sur un coffre, une porte… : le clic suit son cours ; le refus
    // expliqué ne vaut que là où l'on pose ces toiles.
    let lieu_de_pose = nom_ici(host, level, pos).is_some_and(|n| pose_de_toile(&n));
    if en_main(host, stack, VOILE) && lieu_de_pose {
        // Le voile va au-dessus de la culture cliquée par le dessus, ou à côté du bloc cliqué.
        let cible = decale(pos, face);
        if nom_ici(host, level, cible).is_some() {
            return false;
        }
        let dessous = nom_ici(host, level, decale(cible, [0, -1, 0]));
        if !dessous.as_deref().is_some_and(porte_un_voile) {
            dire(host, player, "voile_refuse", vec![]);
            return true;
        }
        return false;
    }
    if en_main(host, stack, OMBRIERE) && lieu_de_pose {
        return tendre(host, player, main, level, pos, face, stack);
    }
    // Accroupi, les deux mains vides : l'état de la culture ; une main gauche pleine garde son
    // clic (P5-D-m3).
    if crate::jeu::bouilloire::main_nue(host, player, main, stack) && player.entity().is_shift_key_down(host).unwrap_or(false) {
        return dire_l_etat(host, player, level, pos);
    }
    false
}

/// Un bloc sur lequel, ou à côté duquel, on pose un voile ou une ombrière : une plante, une terre de
/// champ, un piquet, une clôture, un mur, une toile. Pas un bloc qui s'ouvre (coffre, porte, portillon).
fn pose_de_toile(nom: &str) -> bool {
    plage(nom).is_some()
        || matches!(nom, TERRE_LABOUREE | PAILLAGE | CULTURE_MORTE | VOILE | OMBRIERE | "minecraft:dirt" | "minecraft:grass_block")
        || ((nom.contains("fence") || nom.contains("wall") || nom.ends_with("_log")) && !nom.contains("gate"))
}

fn pailler(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    main: Hand,
    level: LevelRef,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    let (sol, etat) = match terre_visee(host, level, pos) {
        Visee::Terre(sol, etat) => (sol, etat),
        Visee::PasLabouree => {
            dire(host, player, "paillage_terre", vec![]);
            return true;
        }
        Visee::PlanteRefusee => {
            dire(host, player, "paillage_plante", vec![]);
            return true;
        }
        Visee::Rien => return false,
    };
    if etat.split('[').next() == Some(PAILLAGE) {
        dire(host, player, "paillage_deja", vec![]);
        return true;
    }
    let humidite = proprietes(&etat).get("moisture").and_then(|m| m.parse::<u8>().ok()).unwrap_or(0).min(7);
    if poser(host, level, sol, &format!("{PAILLAGE}[moisture={humidite}]")) {
        prendre_un(host, player, main, stack);
        son(host, player, "minecraft:block.grass.place");
        dire(host, player, "paillage_fait", vec![]);
    }
    true
}

/// Une ombrière en main : par le dessus d'une ombrière, la toile se prolonge d'une case dans la
/// direction du regard (revue E9) ; ailleurs, la pose sans appui est refusée avec un mot (E10).
fn tendre(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    main: Hand,
    level: LevelRef,
    pos: [i32; 3],
    face: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    let prolonge = face == [0, 1, 0] && nom_ici(host, level, pos).as_deref() == Some(OMBRIERE);
    let cible = if prolonge {
        let regard = player.entity().view_vector(host).unwrap_or([0.0, 0.0, 1.0]);
        decale(pos, direction_du_regard(regard))
    } else {
        decale(pos, face)
    };
    if nom_ici(host, level, cible).is_some() {
        if prolonge {
            dire(host, player, "ombriere_occupee", vec![]);
        }
        return prolonge;
    }
    let case = |q: [i32; 3]| classer(nom_ici(host, level, q).as_deref());
    if !ombriere_appuyee(cible, &case) {
        dire(host, player, "ombriere_refusee", vec![Text::literal(PORTEE_OMBRIERE.to_string())]);
        return true;
    }
    if !prolonge {
        return false; // le jeu la pose, la règle de pose l'accepte
    }
    // La toile prolongée se pose à côté du bloc cliqué, par le mod : le jeu ne vérifie rien là
    // (P5-D-M1). L'API ne dit pas si un lieu est protégé (protection du point d'apparition,
    // terrains d'un autre mod) : `peut_construire` ne regarde que le joueur et répond comme pour
    // le bloc cliqué. La prolongation reste donc dans le chunk du bloc cliqué, que le jeu a laissé
    // toucher ; au-delà, la toile se pose par une face de côté, par le jeu et ses protections.
    if !meme_chunk(pos, cible) {
        dire(host, player, "ombriere_autre_chunk", vec![]);
        return true;
    }
    if !crate::peut_construire(host, player, cible, [0, 1, 0], stack) {
        dire(host, player, "lieu_protege", vec![]);
        return true;
    }
    if poser(host, level, cible, OMBRIERE) {
        prendre_un(host, player, main, stack);
        son(host, player, "minecraft:block.wool.place");
    }
    true
}

/// Deux positions dans le même chunk.
fn meme_chunk(a: [i32; 3], b: [i32; 3]) -> bool {
    a[0] >> 4 == b[0] >> 4 && a[2] >> 4 == b[2] >> 4
}

/// Accroupi, main vide, clic droit sur une culture : son état, ses seuils et la température (E6).
fn dire_l_etat(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(nom) = nom_ici(host, level, pos) else { return false };
    let Some(pl) = plage(&nom) else { return false };
    let dimension = level.dimension().id(host).map(|d| d.to_string()).unwrap_or_default();
    let lumiere_ciel = level.brightness(host, LightLayer::Sky, pos).unwrap_or(15);
    let pluie = level.is_raining_at(host, decale(pos, [0, 1, 0])).unwrap_or(false);
    let Some((t, biome)) = temperature(&dimension, pos, lumiere_ciel, pluie) else {
        dire(host, player, "etat_culture_inconnu", vec![nom_traduit(&nom)]);
        return true;
    };
    let humide = etat_texte(host, level, decale(pos, [0, -1, 0]))
        .is_some_and(|e| proprietes(&e).get("moisture") == Some(&"7"));
    let est = |p: [i32; 3], n: &str| nom_ici(host, level, p).as_deref() == Some(n);
    let s = situation(&est, humide, pos, &pl, t, 0.0);
    let vitesse = (vitesse_situee(&pl, t, &biome, &s) * 100.0).round();
    let chaleur = chaleur_mortelle(&pl, &s).map_or_else(|| Text::literal("—"), degres);
    dire(
        host,
        player,
        "etat_culture",
        vec![nom_traduit(&nom), degres(t), degres(gel_protege(&pl, &s)), chaleur, Text::literal(format!("{vitesse}"))],
    );
    true
}

/// La poudre d'os sur une culture, côté serveur : `Some(false)` la refuse quand la culture ne
/// pourrait pas pousser d'elle-même (gel, chaleur, cave, vitesse nulle ; revue F2).
pub fn poudre_d_os(host: &mut dyn ServerHost, dimension: LevelDimension, pos: [i32; 3], state: BlockState) -> Option<bool> {
    if !module_actif() {
        return None;
    }
    let dim = nom_dimension(dimension);
    let level = host.level(&dim)?;
    let nom = host.block_state_string(state)?.split('[').next()?.to_string();
    let pl = plage(&nom)?;
    let lumiere_ciel = level.brightness(host, LightLayer::Sky, pos).unwrap_or(15);
    let pluie = level.is_raining_at(host, decale(pos, [0, 1, 0])).unwrap_or(false);
    let (t, biome) = temperature(&dim, pos, lumiere_ciel, pluie)?;
    let mut jours_sans_ciel = 0.0;
    if !pl.cave && lumiere_ciel == 0 && dimension_a_ciel(&dim) {
        let chunk = Holder::Chunk([pos[0] >> 4, pos[2] >> 4]);
        if let Ok(Some(c)) = CULTURES.get_existing(host.attachments(), chunk)
            && let Some(debut) = c.depuis.get(&pos)
        {
            jours_sans_ciel = crate::jeu::etat::game_time().saturating_sub(*debut).max(0) as f32 / 24_000.0;
        }
    }
    let humide = etat_texte(host, level, decale(pos, [0, -1, 0]))
        .is_some_and(|e| proprietes(&e).get("moisture") == Some(&"7"));
    let est = |p: [i32; 3], n: &str| nom_ici(host, level, p).as_deref() == Some(n);
    let s = situation(&est, humide, pos, &pl, t, jours_sans_ciel);
    Some(poudre_d_os_permise(&pl, t, &biome, &s))
}

/// La culture que sème une graine, pour les seuils de son infobulle (revue E6).
pub fn culture_de_la_graine(objet: &str) -> Option<&'static str> {
    Some(match objet {
        "minecraft:wheat_seeds" => "minecraft:wheat",
        "minecraft:carrot" => "minecraft:carrots",
        "minecraft:potato" => "minecraft:potatoes",
        "minecraft:beetroot_seeds" => "minecraft:beetroots",
        "minecraft:pumpkin_seeds" => "minecraft:pumpkin_stem",
        "minecraft:melon_seeds" => "minecraft:melon_stem",
        "minecraft:sweet_berries" => "minecraft:sweet_berry_bush",
        "minecraft:cocoa_beans" => "minecraft:cocoa",
        "realistic_survival:flax_seeds" => "realistic_survival:flax",
        "realistic_survival:barley_seeds" => ORGE,
        "realistic_survival:rye_seeds" => SEIGLE,
        _ => return None,
    })
}

/// La ligne des seuils d'une graine : « Pousse de 12 à 24 °C, gèle sous -6 °C, souffre au-dessus de
/// 38 °C. »
pub fn seuils_de_la_graine(objet: &str) -> Option<Text> {
    let pl = plage(culture_de_la_graine(objet)?)?;
    let chaleur = pl.chaleur.map_or_else(|| Text::literal("—"), degres);
    Some(Text::translate(
        "infobulle.realistic_survival.seuils_culture",
        vec![degres(pl.optimum_bas), degres(pl.optimum_haut), degres(pl.gel), chaleur],
    ))
}

/// La clé de l'infobulle d'un objet du lot D (`infobulle.realistic_survival.<clé>`).
pub fn infobulle(id: &str) -> Option<&'static str> {
    Some(match id {
        PAILLE => "straw",
        "realistic_survival:flax_seeds" => "flax_seeds",
        "realistic_survival:barley_seeds" => "barley_seeds",
        "realistic_survival:rye_seeds" => "rye_seeds",
        ORGE => "barley",
        SEIGLE => "rye",
        VOILE => "winter_fleece",
        OMBRIERE => "shade_cloth",
        _ => return None,
    })
}

/// Les messages du lot D, qui doivent être dans les deux langues.
pub const MESSAGES: [&str; 15] = [
    "paillage_fait",
    "paillage_deja",
    "paillage_terre",
    "paillage_plante",
    "voile_refuse",
    "ombriere_refusee",
    "ombriere_occupee",
    "poudre_refusee",
    "mort_gel",
    "mort_chaleur",
    "mort_secheresse",
    "mort_ombre",
    "gel_menace",
    "etat_culture",
    "etat_culture_inconnu",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::cultures::{
        HAUTEUR_OMBRIERE, PERTE_POUSSE_VOILE, PROTECTION_OMBRIERE, PROTECTION_PAILLAGE, PROTECTION_VOILE,
    };
    use mod_api::serde_json::{Value, from_str};

    fn langues() -> (Value, Value) {
        (
            from_str(include_str!("../../assets/realistic_survival/lang/fr_fr.json")).unwrap(),
            from_str(include_str!("../../assets/realistic_survival/lang/en_us.json")).unwrap(),
        )
    }

    #[test]
    fn une_culture_tuee_laisse_une_culture_morte_sauf_le_cacao() {
        for c in [
            "minecraft:wheat", ORGE, SEIGLE, "minecraft:carrots", "minecraft:potatoes", "minecraft:beetroots",
            "minecraft:pumpkin_stem", "minecraft:attached_pumpkin_stem", "minecraft:melon_stem",
            "minecraft:attached_melon_stem", "minecraft:sweet_berry_bush",
        ] {
            assert_eq!(remplacant(c), CULTURE_MORTE, "{c}");
        }
        assert_eq!(remplacant("minecraft:cocoa"), "minecraft:air");
        // la canne et le cactus ne sont ni tués ni remplacés : leur « age » n'est pas un stade
        assert!(sans_stade("minecraft:sugar_cane") && sans_stade("minecraft:cactus"));
        assert!(!sans_stade("minecraft:wheat"));
        // une tige attachée n'a pas de stade : `pousse` ne la fait pas reculer (branche `None`)
        assert!(plage("minecraft:attached_pumpkin_stem").is_some());
    }

    #[test]
    fn la_terre_paillee_porte_les_cultures_des_champs() {
        for c in ["minecraft:wheat", ORGE, SEIGLE, "realistic_survival:flax", "minecraft:carrots", "minecraft:pumpkin_stem"] {
            assert!(culture_des_champs(c), "{c}");
        }
        for c in ["minecraft:cocoa", "minecraft:sugar_cane", "minecraft:poppy", "minecraft:red_mushroom", CULTURE_MORTE] {
            assert!(!culture_des_champs(c), "{c}");
        }
        assert!(fruit_de_tige("minecraft:pumpkin") && fruit_de_tige("minecraft:melon"));
    }

    #[test]
    fn le_voile_se_pose_sur_les_cultures_des_champs_les_baies_et_la_culture_morte() {
        for c in ["minecraft:wheat", ORGE, CULTURE_MORTE, "minecraft:sweet_berry_bush", "minecraft:carrots"] {
            assert!(porte_un_voile(c), "{c}");
        }
        for c in ["minecraft:farmland", "minecraft:red_mushroom", "minecraft:cactus", "minecraft:sugar_cane", "minecraft:cocoa"] {
            assert!(!porte_un_voile(c), "{c}");
        }
    }

    /// Un petit monde pour l'ombrière : les blocs posés, le reste est de l'air.
    fn monde<'a>(blocs: &'a [([i32; 3], &'a str)]) -> impl Fn([i32; 3]) -> Case + 'a {
        move |p| classer(blocs.iter().find(|(q, _)| *q == p).map(|(_, n)| *n))
    }

    #[test]
    fn l_ombriere_cherche_un_appui_reel_a_huit_blocs_au_plus() {
        let piquet = ([0, 0, 0], "minecraft:oak_fence");
        // sur le piquet
        assert!(ombriere_appuyee([0, 1, 0], &monde(&[piquet])));
        // seule en l'air : refusée
        assert!(!ombriere_appuyee([5, 1, 0], &monde(&[piquet])));
        // une toile de 3 cases tenue par un piquet
        let toile = [piquet, ([0, 1, 0], OMBRIERE), ([1, 1, 0], OMBRIERE), ([2, 1, 0], OMBRIERE)];
        assert!(ombriere_appuyee([3, 1, 0], &monde(&toile)));
        // le piquet retiré : la toile ne tient plus (deux toiles ne se tiennent pas l'une l'autre)
        assert!(!ombriere_appuyee([3, 1, 0], &monde(&toile[1..])));
        assert!(!ombriere_appuyee([1, 1, 0], &monde(&toile[1..])));
        // une chaîne de 8 toiles tient, la 10e case est trop loin
        let mut longue: Vec<([i32; 3], &str)> = vec![piquet];
        for x in 0..=8 {
            longue.push(([x, 1, 0], OMBRIERE));
        }
        // la toile en [8] touche le piquet en 8 pas ; celle en [9], en 9 : trop loin
        assert!(ombriere_appuyee([8, 1, 0], &monde(&longue[..9])));
        assert!(!ombriere_appuyee([9, 1, 0], &monde(&longue)));
        // jamais sur une autre ombrière, jamais sur une culture
        assert!(!ombriere_appuyee([0, 2, 0], &monde(&toile)));
        assert!(!ombriere_appuyee([0, 1, 0], &monde(&[([0, 0, 0], "minecraft:wheat")])));
        assert!(!ombriere_appuyee([0, 1, 0], &monde(&[([0, 0, 0], VOILE)])));
        // contre un mur
        assert!(ombriere_appuyee([0, 1, 0], &monde(&[([1, 1, 0], "minecraft:stone_bricks")])));
    }

    #[test]
    fn les_toiles_n_empechent_pas_d_ouvrir_un_coffre() {
        for n in ["minecraft:wheat", "minecraft:oak_fence", "minecraft:cobblestone_wall", "minecraft:spruce_log", OMBRIERE, TERRE_LABOUREE] {
            assert!(pose_de_toile(n), "{n}");
        }
        for n in ["minecraft:chest", "minecraft:oak_fence_gate", "minecraft:oak_door", "minecraft:crafting_table"] {
            assert!(!pose_de_toile(n), "{n}");
        }
    }

    #[test]
    fn l_ombriere_se_prolonge_dans_la_direction_du_regard() {
        assert_eq!(direction_du_regard([0.9, -0.4, 0.1]), [1, 0, 0]);
        assert_eq!(direction_du_regard([0.1, -0.4, -0.9]), [0, 0, -1]);
        assert_eq!(direction_du_regard([-0.6, -0.7, 0.3]), [-1, 0, 0]);
    }

    #[test]
    fn la_culture_morte_tombe_en_poussiere_en_quatre_etapes() {
        assert_eq!(prochain_fane(0), Some(1));
        assert_eq!(prochain_fane(2), Some(3));
        assert_eq!(prochain_fane(3), None);
        // environ 3 jours : 4 étapes, un tic aléatoire toutes les 4096 / 3 tics de jeu (vitesse 3)
        let jours = 4.0 / CHANCE_FANER * 4096.0 / 3.0 / 24_000.0;
        assert!((2.5..3.5).contains(&jours), "{jours}");
    }

    #[test]
    fn chaque_culture_a_stades_a_son_age_mur() {
        for c in ["minecraft:wheat", ORGE, SEIGLE, "realistic_survival:flax", "minecraft:beetroots", "minecraft:sweet_berry_bush", "minecraft:cocoa"] {
            assert!(plage(c).is_some() && age_mur(c).is_some(), "{c}");
        }
        assert_eq!(age_mur("minecraft:beetroots"), Some(3));
        assert_eq!(age_mur("minecraft:cocoa"), Some(2));
        assert!(age_mur("minecraft:sugar_cane").is_none());
    }

    #[test]
    fn les_tiges_mures_et_attachees_sont_sondees() {
        // P5-D-m2 : les tiges ne meurent plus jamais une fois mûres ou attachées à leur fruit.
        assert!(mure_sans_tic("minecraft:pumpkin_stem", "minecraft:pumpkin_stem[age=7]"));
        assert!(!mure_sans_tic("minecraft:melon_stem", "minecraft:melon_stem[age=3]"));
        assert!(mure_sans_tic("minecraft:attached_melon_stem", "minecraft:attached_melon_stem[facing=north]"));
        assert!(mure_sans_tic("minecraft:wheat", "minecraft:wheat[age=7]"));
        assert!(!mure_sans_tic("minecraft:wheat", "minecraft:wheat[age=6]"));
        for t in TIGES_ATTACHEES {
            assert!(plage(t).is_some(), "{t}");
        }
    }

    #[test]
    fn la_toile_ne_se_prolonge_que_dans_son_chunk() {
        assert!(meme_chunk([0, 64, 0], [15, 64, 15]));
        assert!(!meme_chunk([15, 64, 0], [16, 64, 0]));
        assert!(!meme_chunk([0, 64, 0], [0, 64, -1]));
        assert!(meme_chunk([-1, 64, -16], [-16, 64, -1]));
    }

    #[test]
    fn l_alerte_de_gel_se_tait_quand_le_gel_est_la() {
        // P5-D-m2 : à -18 °C, la culture qui survit au tirage n'est pas « en vue » du gel.
        let ble = plage("minecraft:wheat").unwrap();
        let s = Situation::default();
        let seuil = gel_protege(&ble, &s);
        assert!(alerte_de_gel(&ble, seuil + 1.0, &s));
        assert!(alerte_de_gel(&ble, seuil, &s));
        assert!(!alerte_de_gel(&ble, seuil - 0.5, &s));
        assert!(!alerte_de_gel(&ble, -18.0, &s));
        assert!(!alerte_de_gel(&ble, seuil + 5.0, &s));
    }

    #[test]
    fn les_seuils_des_graines_suivent_les_plages() {
        for g in [
            "minecraft:wheat_seeds", "minecraft:carrot", "minecraft:potato", "minecraft:beetroot_seeds",
            "minecraft:pumpkin_seeds", "minecraft:melon_seeds", "minecraft:sweet_berries", "minecraft:cocoa_beans",
            "realistic_survival:flax_seeds", "realistic_survival:barley_seeds", "realistic_survival:rye_seeds",
        ] {
            assert!(plage(culture_de_la_graine(g).unwrap()).is_some(), "{g}");
        }
        assert!(culture_de_la_graine("minecraft:bread").is_none());
    }

    #[test]
    fn chaque_objet_du_lot_d_a_son_infobulle_dans_les_deux_langues() {
        let (fr, en) = langues();
        for id in [PAILLE, "realistic_survival:flax_seeds", "realistic_survival:barley_seeds", "realistic_survival:rye_seeds", ORGE, SEIGLE, VOILE, OMBRIERE] {
            let cle = format!("infobulle.realistic_survival.{}", infobulle(id).unwrap());
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
            // le voile et l'ombrière sont les objets de leurs blocs : ils portent le nom du bloc
            let genre = if [VOILE, OMBRIERE].contains(&id) { "block" } else { "item" };
            let nom = format!("{genre}.{}", id.replace(':', "."));
            assert!(fr[&nom].is_string() && en[&nom].is_string(), "{nom}");
        }
        for cle in MESSAGES.iter().map(|c| format!("message.realistic_survival.{c}")).chain(["infobulle.realistic_survival.seuils_culture".to_string()]) {
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
        for bloc in [ORGE, SEIGLE, CULTURE_MORTE, PAILLAGE, VOILE, OMBRIERE] {
            let cle = format!("block.{}", bloc.replace(':', "."));
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
        // autant d'arguments en français qu'en anglais
        for cle in MESSAGES {
            let cle = format!("message.realistic_survival.{cle}");
            let n = |v: &Value| v[&cle].as_str().unwrap().matches("%s").count();
            assert_eq!(n(&fr), n(&en), "{cle}");
        }
    }

    #[test]
    fn les_textes_suivent_les_constantes_du_domaine() {
        // Revue F9 : les chiffres écrits par le générateur sont ceux du code.
        let (fr, en) = langues();
        let texte = |v: &Value, c: &str| v[format!("infobulle.realistic_survival.{c}")].as_str().unwrap().to_string();
        for (v, sp) in [(&fr, " "), (&en, "\u{a0}")] {
            let deg = |x: f32| format!("{x:.0}{sp}°C");
            assert!(texte(v, "straw").contains(&format!("+{}", deg(PROTECTION_PAILLAGE))));
            assert!(texte(v, "winter_fleece").contains(&format!("+{}", deg(PROTECTION_VOILE))));
            assert!(texte(v, "winter_fleece").contains(&format!("{:.0}", PERTE_POUSSE_VOILE * 100.0)));
            assert!(texte(v, "shade_cloth").contains(&format!("-{}", deg(PROTECTION_OMBRIERE))));
            assert!(texte(v, "shade_cloth").contains(&HAUTEUR_OMBRIERE.to_string()));
            for (graine, culture) in [("barley_seeds", ORGE), ("rye_seeds", SEIGLE)] {
                let pl = plage(culture).unwrap();
                let t = texte(v, graine);
                assert!(t.contains(&format!("{:.0}", pl.gel)) && t.contains(&format!("{:.0}", pl.optimum_haut)), "{t}");
            }
        }
        let message = fr["message.realistic_survival.paillage_fait"].as_str().unwrap();
        assert!(message.contains(&format!("{PROTECTION_PAILLAGE:.0} °C")), "{message}");
        let message_en = en["message.realistic_survival.paillage_fait"].as_str().unwrap();
        assert!(message_en.contains(&format!("{PROTECTION_PAILLAGE:.0}\u{a0}°C")), "{message_en}");
    }
}
