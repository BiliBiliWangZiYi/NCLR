//! La glace fond et l'eau gèle (§8.5, décisions du 14/12/2026) : chaque bloc de glace a une réserve
//! de froid ; la chaleur qu'il absorbe sans dépasser son plafond, quand ce qui l'entoure est
//! au-dessus de 0 °C, s'en retire, et vide, il fond en eau (dans le Nether, l'eau s'évapore). Passé
//! les quatre cinquièmes, il goutte. En miroir, une source d'eau qui perd du froid sous 0 °C gèle
//! quand elle en a perdu assez. La glace devient une ressource à entretenir.
//!
//! La simulation de la zone du joueur dit, à chaque seconde, la chaleur absorbée par chaque bloc
//! de glace (`noter`) ; le tic du niveau l'ajoute à ce que le chunk garde du bloc et le fait fondre
//! (`appliquer`). Le total vit dans une pièce jointe du chunk : il survit à la fermeture du monde.
//!
//! Limites admises : la glace ne fond que dans la zone suivie d'un joueur, avec le modèle
//! thermique ; deux joueurs dont les zones se recouvrent la comptent deux fois (multijoueur, O9).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{
    BlockState, BlockUpdateFlags, ClientHost, Compound, EquipmentSlot, Hand, Holder, ItemStack,
    LevelRef, ParticleKey, ParticleOptions, PlayerRef, ServerHost, StatType, Tag, Text,
};

use crate::jeu::etat::{GLACE, GlaceEntamee, MAX_GLACES_PAR_CHUNK, verrou};
use crate::jeu::file::FileParDimension;
use crate::jeu::lecture::{bloc_a, est_air};

/// Ce qu'un bloc a échangé : position, joules, réserve entière du bloc. Une réserve négative note le
/// froid perdu par une source d'eau qui gèle ; positive, la chaleur absorbée par une glace qui fond.
type Note = ([i32; 3], f32, f32);
static FILE: FileParDimension<Note> = FileParDimension::new(8192);
/// Blocs fondus, blocs gelés, et notes perdues faute de place dans la file, depuis le démarrage du
/// serveur.
static COMPTES: Mutex<Comptes> = Mutex::new(Comptes { fondus: 0, geles: 0, perdues: 0 });
/// Une glace qui a absorbé plus que cette part de sa réserve goutte.
const GOUTTE: f32 = 0.8;

#[derive(Clone, Copy, Debug, Default)]
pub struct Comptes {
    pub fondus: u64,
    pub geles: u64,
    pub perdues: u64,
}

/// Les glaces que le mod fait fondre et récolter. La glace givrée fond déjà d'elle-même dans le jeu.
pub const GLACES: [&str; 3] = ["minecraft:ice", "minecraft:packed_ice", "minecraft:blue_ice"];

/// Le froid de la glace est-il suivi ? Il ne fond que par la simulation des pièces : il faut le
/// module température et le module habitat (P3-m3).
fn froid_suivi() -> bool {
    let r = crate::jeu::etat::reglages();
    r.modules.temperature && r.modules.habitat
}

fn est_glace(nom: &str) -> bool {
    GLACES.contains(&nom)
}

/// Le chunk qui garde ce qu'un bloc a échangé.
fn chunk_de(pos: [i32; 3]) -> Holder {
    Holder::Chunk([pos[0] >> 4, pos[2] >> 4])
}

/// Le froid qu'une glace de cette réserve absorbe avant de fondre (ou qu'une eau perd avant de
/// geler) : le réglage allonge d'autant la fonte et le gel.
fn seuil_de(reserve: f32) -> f32 {
    reserve.abs() * crate::jeu::etat::reglages().reserve_glace
}

fn pousser(dimension: &str, notes: Vec<([i32; 3], f32, f32)>, signe: f32) {
    for (pos, joules, reserve) in notes {
        if joules.is_finite()
            && joules > 0.0
            && reserve.is_finite()
            && reserve > 0.0
            && !FILE.pousser(dimension, (pos, joules, signe * reserve))
        {
            verrou(&COMPTES).perdues += 1;
        }
    }
}

/// La simulation a retiré du froid à ces blocs de glace (position, joules, réserve).
pub fn noter(dimension: &str, fonte: Vec<([i32; 3], f32, f32)>) {
    pousser(dimension, fonte, 1.0);
}

/// La simulation a retiré de la chaleur à ces sources d'eau sous 0 °C (position, joules, froid à
/// perdre pour geler).
pub fn noter_gel(dimension: &str, gel: Vec<([i32; 3], f32, f32)>) {
    pousser(dimension, gel, -1.0);
}

/// Le bloc est-il encore celui qui a été noté : une glace pour la fonte, une source d'eau (douce ou
/// de mer) pour le gel ? L'eau de mer gèle en glace ordinaire, qui rend de l'eau douce en fondant.
fn toujours_la(host: &dyn mod_api::Host, ici: LevelRef, pos: [i32; 3], gel: bool) -> Option<bool> {
    let bloc = bloc_a(host, ici, pos)?;
    Some(if gel {
        (&*bloc.nom == "minecraft:water" || &*bloc.nom == crate::jeu::mer::BLOC)
            && ici.fluid_state(host, pos).is_some_and(|f| f.is_source())
    } else {
        est_glace(&bloc.nom)
    })
}

/// Applique la part de la file qui vise `ici`, la dimension en cours de tic : une lecture et une
/// écriture de la pièce jointe par chunk.
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    let a_faire = FILE.prendre_pour(host, ici);
    if a_faire.is_empty() {
        return;
    }
    let mut par_chunk: HashMap<[i32; 2], Vec<Note>> = HashMap::new();
    for e in a_faire {
        par_chunk.entry([e.0[0] >> 4, e.0[2] >> 4]).or_default().push(e);
    }
    let nether = host.level("minecraft:the_nether") == Some(ici);
    // Dans le Nether, l'eau s'évapore, comme la glace cassée du jeu.
    let eau = host.block_state_id(if nether { "minecraft:air" } else { "minecraft:water" });
    let glace = host.block_state_id("minecraft:ice");
    let maintenant = ici.game_time(host).unwrap_or(0);
    let goutte = goutte();
    let mut gouttes = HashSet::new();
    for (chunk, entrees) in par_chunk {
        let holder = Holder::Chunk(chunk);
        // `get_existing` : un chunk dont aucune note ne reste ne reçoit pas de table vide (P4-m2) ;
        // la table n'est écrite que si elle change.
        let Ok(existante) = GLACE.get_existing(host.attachments(), holder) else {
            continue;
        };
        // Une table d'une version plus récente du mod : rien n'y fond ni n'y gèle par cette version.
        if existante.as_ref().is_some_and(|c| c.inconnu.is_some()) {
            continue;
        }
        let mut c = existante.unwrap_or_default();
        let mut change = false;
        let mut elague = false;
        for (pos, joules, reserve) in entrees {
            let gel = reserve < 0.0;
            // Chunk non chargé : on ne sait pas ce qu'il y a, la réserve reste telle quelle.
            let Some(la) = toujours_la(host, ici, pos, gel) else {
                continue;
            };
            if !la {
                // Le bloc a été cassé ou remplacé : ce qu'il avait échangé part avec lui.
                change |= c.absorbe.remove(&pos).is_some();
                continue;
            }
            // L'eau gèle par sa surface, jamais dans le Nether : ailleurs, rien ne s'accumule.
            if gel && (nether || !en_surface(host, ici, pos)) {
                change |= c.absorbe.remove(&pos).is_some();
                continue;
            }
            let reserve_j = reserve.round() as i64;
            let deja = match c.absorbe.get(&pos) {
                // Un bloc d'une autre sorte a pris la place : il repart de zéro. Une eau qui a
                // cessé de perdre du froid pendant un redoux repart de zéro aussi : elle a regagné
                // ce qu'elle avait perdu.
                Some(&(j, r, quand)) if r == reserve_j && !(gel && redoux(quand, maintenant)) => j,
                _ => 0,
            };
            let total = deja.saturating_add(joules.round() as i64);
            let seuil = seuil_de(reserve);
            let devient = if gel { glace } else { eau };
            if total as f32 >= seuil
                && !(gel && occupe(host, ici, pos))
                && let Some(s) = devient
                && ici.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
                    == Ok(true)
            {
                c.absorbe.remove(&pos);
                change = true;
                let mut n = verrou(&COMPTES);
                if gel { n.geles += 1 } else { n.fondus += 1 }
                continue;
            }
            if !gel && total as f32 >= GOUTTE * seuil && gouttes.len() < MAX_GOUTTES {
                gouttes.insert(pos);
            }
            if !c.absorbe.contains_key(&pos) && c.absorbe.len() >= MAX_GLACES_PAR_CHUNK {
                // Une seule fois par chunk et par tic : un chunk encore plein ne se relit pas.
                if elague {
                    continue;
                }
                elague = true;
                elaguer(host, ici, chunk, &mut c, maintenant);
            }
            if c.absorbe.contains_key(&pos) || c.absorbe.len() < MAX_GLACES_PAR_CHUNK {
                c.absorbe.insert(pos, (total, reserve_j, maintenant));
                change = true;
            }
        }
        if change {
            let _ = GLACE.set(host.attachments(), holder, c);
        }
    }
    // Une glace presque fondue goutte : par-dessous si rien ne la porte, sinon sur le dessus (une
    // glace posée au sol). Le joueur voit qu'il faut la remplacer.
    if let Some(options) = goutte
        && !gouttes.is_empty()
    {
        let points: Vec<[f64; 3]> = gouttes
            .into_iter()
            .map(|p| {
                let dessous = bloc_a(host, ici, [p[0], p[1] - 1, p[2]]);
                let y = if dessous.is_some_and(|b| est_air(&b.nom)) {
                    p[1] as f64 - 0.05
                } else {
                    p[1] as f64 + 1.05
                };
                [p[0] as f64 + 0.5, y, p[2] as f64 + 0.5]
            })
            .collect();
        let _ = ici.send_particles_at(host, &options, None, &points, [0.25, 0.0, 0.25], 0.0, 1);
    }
}

/// Au plus tant de glaces gouttent à chaque tic d'une dimension : assez pour qu'on le voie, sans
/// noyer les joueurs proches sous les paquets.
const MAX_GOUTTES: usize = 64;

/// Sans perte de froid depuis tant de tics (deux heures de jeu), l'eau a connu un redoux : ce
/// qu'elle avait perdu ne compte plus. Elle gèle d'une traite, pas par nuits froides cumulées.
const REDOUX: i64 = 2_000;

fn redoux(quand: i64, maintenant: i64) -> bool {
    maintenant.saturating_sub(quand) > REDOUX || maintenant < quand
}

/// L'eau gèle par sa surface : de l'air au-dessus. Une mare gelée garde son eau dessous.
fn en_surface(host: &mut dyn ServerHost, ici: LevelRef, pos: [i32; 3]) -> bool {
    // Air des cavernes et du vide compris (P3-m1).
    bloc_a(host, ici, [pos[0], pos[1] + 1, pos[2]]).is_some_and(|b| est_air(&b.nom))
}

/// Quelqu'un est dans l'eau : on ne l'enferme pas dans la glace, elle gèlera quand il en sortira.
fn occupe(host: &mut dyn ServerHost, ici: LevelRef, pos: [i32; 3]) -> bool {
    let min = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    ici.entities_in(host, min, max).is_none_or(|e| !e.is_empty())
}

/// La goutte d'eau du jeu (celle qui tombe d'un plafond mouillé), demandée au chargement du mod.
static GOUTTE_CLE: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

pub fn retenir_goutte(cle: ParticleKey) {
    let _ = GOUTTE_CLE.set(cle);
}

fn goutte() -> Option<ParticleOptions> {
    GOUTTE_CLE.get().map(|&k| ParticleOptions::simple(k))
}

/// Le chunk est plein : retire les entrées dont le bloc n'est plus celui noté (cassé par un piston,
/// une explosion), qui sont hors du chunk (sauvegarde abîmée) ou dont l'eau a connu un redoux. Un
/// bloc non chargé est gardé.
fn elaguer(
    host: &mut dyn ServerHost,
    ici: LevelRef,
    chunk: [i32; 2],
    c: &mut GlaceEntamee,
    maintenant: i64,
) {
    c.absorbe.retain(|p, (_, r, quand)| {
        [p[0] >> 4, p[2] >> 4] == chunk
            && !(*r < 0 && redoux(*quand, maintenant))
            && toujours_la(host, ici, *p, *r < 0).unwrap_or(true)
    });
}

/// Hook `break_block` : un joueur casse une glace (ordinaire, compactée ou bleue) à la pioche. Sans
/// Toucher de soie, le jeu ne la rend pas et laisse de l'eau à sa place ; ici, une pioche
/// ordinaire suffit : le bloc tombe tel quel, sans eau, et la pioche s'use d'un point, comme sur
/// la pierre (§8.5, décision du 14/12/2026). Vrai si le mod a cassé le bloc : le jeu ne doit
/// alors plus rien faire. Le créatif, et toute autre main, gardent la règle du jeu.
///
/// Limites : les autres mods n'entendent pas une casse par un joueur (journal, quêtes) mais une casse par le
/// niveau ; un mod qui casse pour le joueur (filon) voit la casse refusée et la glace tombe au sol.
pub fn recolter(host: &mut dyn ServerHost, pos: [i32; 3], state: BlockState) -> bool {
    if !froid_suivi() {
        return false;
    }
    let Some(joueur) = host.players().acting_player() else {
        return false;
    };
    if joueur.is_creative(host).unwrap_or(true) {
        return false;
    }
    let nom = crate::jeu::lecture::info(host, state).nom.to_string();
    if !est_glace(&nom) {
        return false;
    }
    let main = mod_api::ItemPlace::PlayerHand { player: joueur.uuid(), hand: Hand::Main };
    // Une main vide n'a pas de pile : c'est « sans pioche ».
    let outil = main.stack(host);
    let pioche = outil.as_ref().is_some_and(|o| {
        host.registry_entry("minecraft:item", &o.item().id(host))
            .and_then(|e| host.registry_entry_in_tag(&e, "minecraft:pickaxes"))
            .unwrap_or(false)
    });
    // Le Toucher de soie rend la glace avec tout outil dans le jeu : le mod la récolte alors aussi,
    // pour que le froid restant la suive.
    let Some(outil) = outil.filter(|o| pioche || toucher_de_soie(o)) else {
        conseiller_la_pioche(host, joueur);
        return false;
    };
    let Some(objet) = mod_api::Identifier::parse(&nom)
        .ok()
        .and_then(|id| host.item_key(&id))
        .map(ItemStack::of)
    else {
        return false;
    };
    let Some(level) = joueur.level(host) else {
        return false;
    };
    // Un écouteur passé avant a pu changer le bloc sans refuser la casse : on ne casse que de la
    // glace de la même sorte.
    if bloc_a(host, level, pos).is_none_or(|b| *b.nom != *nom) {
        return false;
    }
    // Ce que la glace avait absorbé, lu avant que la casse ne l'efface.
    let pourcent = froid_du_bloc(host, pos, &nom);
    // Le bloc part sans rien laisser tomber ni d'eau, puis la glace tombe comme une récolte.
    if !matches!(level.destroy_block(host, pos, false, None, false), Ok(Some(_))) {
        return false;
    }
    // Une glace sous la dizaine aurait fondu sur place : rien ne tombe.
    if pourcent > 0 {
        let mut objet = objet;
        if pourcent < 100 {
            let _ = objet.apply_components(&marque_froid(pourcent));
        }
        let _ = level.pop_resource(host, pos, objet);
    }
    let _ = mod_api::LivingRef::new(joueur.entity()).hurt_and_break(host, EquipmentSlot::MainHand, 1);
    // Ce que le jeu compte pour un bloc miné : la statistique, l'usage de l'outil, la fatigue.
    let _ = joueur.award_stat(host, StatType::Mined, &nom, 1);
    let outil_id = outil.item().id(host);
    let _ = joueur.award_stat(host, StatType::Used, &outil_id, 1);
    let _ = joueur.add_exhaustion(host, 0.005);
    true
}

// ------------------------------------------------------------ le froid restant suit la glace

/// La clé, dans `minecraft:custom_data` de l'objet, du froid qui reste à une glace ramassée
/// entamée, en pour cent de sa réserve (décision du 14/12/2026 : la glace garde sa capacité
/// d'absorption thermique quand on la déplace). Absente : une glace entière.
const CLE_FROID: &str = "realistic_survival:froid";

/// Le froid qui reste, en pour cent, arrondi à la dizaine inférieure pour que les glaces
/// s'empilent. Une glace qui a absorbé moins de `REPRISE` de son seuil reste entière : la reprendre
/// juste après l'avoir posée ne coûte rien. Sous 10 %, 0 : elle aurait fondu sur place.
pub fn froid_restant(absorbe: i64, seuil: f32) -> u8 {
    if !(seuil.is_finite() && seuil > 0.0) {
        return 100;
    }
    let part = absorbe as f32 / seuil;
    if part < REPRISE {
        return 100;
    }
    let reste = (1.0 - part).clamp(0.0, 1.0);
    // La marge garde une glace reposée à sa dizaine (0,6 × 10 donne 5,999… en flottants).
    ((reste * 10.0 + 1e-3).floor() as u8 * 10).min(100)
}

/// Part du seuil absorbée sous laquelle une glace ramassée compte pour entière (2 % : un peu plus
/// d'une demi-journée pour une glace, jamais assez pour gagner du froid en la déplaçant sans cesse).
const REPRISE: f32 = 0.02;

/// La chaleur déjà absorbée qu'on rend à une glace posée avec ce froid restant.
pub fn absorbe_pour(pourcent: u8, seuil: f32) -> i64 {
    let pourcent = pourcent.clamp(1, 100) as f64;
    ((1.0 - pourcent / 100.0) * seuil as f64).round() as i64
}

/// La réserve entière d'une glace (`minecraft:ice`…), en joules, et le seuil de fonte que le
/// réglage en tire.
fn reserve_et_seuil(nom: &str) -> Option<(i64, f32)> {
    let court = nom.strip_prefix("minecraft:")?;
    let reserve = crate::domaine::thermique::bloc_du_nom(court, false, false, 0).reserve?;
    Some((reserve.round() as i64, seuil_de(reserve)))
}

/// Le froid restant de la glace en `pos`, d'après ce que son chunk garde d'elle.
fn froid_du_bloc(host: &mut dyn ServerHost, pos: [i32; 3], nom: &str) -> u8 {
    let Some((reserve, seuil)) = reserve_et_seuil(nom) else {
        return 100;
    };
    // `get_existing` : lire une glace ne pose pas de table vide sur son chunk (P4-m2).
    match GLACE.get_existing(host.attachments(), chunk_de(pos)) {
        Ok(Some(c)) => match c.absorbe.get(&pos) {
            Some(&(total, r, _)) if r == reserve => froid_restant(total, seuil),
            _ => 100,
        },
        Ok(None) | Err(_) => 100,
    }
}

/// Le morceau de composants qui marque une glace entamée.
fn marque_froid(pourcent: u8) -> Compound {
    let mut donnees = Compound::new();
    donnees.insert(CLE_FROID.into(), Tag::Byte(pourcent as i8));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(donnees));
    patch
}

/// Le froid restant que porte l'objet : 100 pour une glace entière ou une valeur hors bornes.
pub fn froid_de_l_objet(objet: &ItemStack) -> u8 {
    objet.components().map_or(100, |c| froid_du_patch(c.as_nbt()))
}

/// Le froid restant écrit dans un morceau de composants (`marque_froid`).
fn froid_du_patch(patch: &Compound) -> u8 {
    match patch.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(d)) => match d.get(&CLE_FROID.into()) {
            Some(Tag::Byte(b)) if (1..100).contains(b) => *b as u8,
            _ => 100,
        },
        _ => 100,
    }
}

/// Partie attachée aux trois glaces : rend au bloc posé le froid qui restait à l'objet, et le dit
/// dans l'infobulle.
#[derive(Clone, Copy)]
pub struct GlaceEntameeObjet;

#[mod_api::horizon_part]
impl mod_api::ItemPart for GlaceEntameeObjet {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        let level = event.placer.and_then(|p| p.level(host));
        poser(host, level, event.pos, event.state, froid_de_l_objet(event.stack));
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let pourcent = froid_de_l_objet(event.stack);
        if pourcent < 100 {
            // Gris comme les lignes d'information du jeu. Le SDK ne dit pas l'ordre des canaux
            // (« rgba ») : ce gris se lit pareil en RGBA et en ARGB.
            let cle = if pourcent <= PRESQUE_VIDE {
                "infobulle.realistic_survival.glace_froid_goutte"
            } else {
                "infobulle.realistic_survival.glace_froid"
            };
            event.lines.push((Text::translate(cle, vec![Text::literal(pourcent.to_string())]), 0xAAAA_AAAA));
        }
    }

    /// Une barre sous l'icône, comme l'usure d'un outil : une glace entamée se voit sans infobulle.
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut mod_api::ItemBarEvent<'_>) {
        let pourcent = froid_de_l_objet(event.stack);
        if pourcent < 100 {
            let couleur = if pourcent <= PRESQUE_VIDE { 0xFFAA55 } else { 0x88CCFF };
            *event.bar = Some((largeur_barre(pourcent), couleur));
        }
    }
}

/// À ce froid restant ou moins, une glace posée goutte (elle a absorbé plus de `GOUTTE`).
const PRESQUE_VIDE: u8 = 20;

/// Largeur de la barre sous l'icône (13 pixels pour une glace entière).
fn largeur_barre(pourcent: u8) -> i32 {
    (pourcent.min(100) as i32 * 13 + 50) / 100
}

/// Une glace est posée : ce que la place gardait d'un ancien bloc s'efface, et une glace entamée
/// reprend la chaleur déjà absorbée. Un chunk plein est d'abord élagué ; s'il le reste, la glace
/// repart entière (rare, au-delà de `MAX_GLACES_PAR_CHUNK` glaces entamées).
fn poser(
    host: &mut dyn ServerHost,
    level: Option<LevelRef>,
    pos: [i32; 3],
    state: BlockState,
    pourcent: u8,
) {
    let nom = crate::jeu::lecture::info(host, state).nom.to_string();
    let chunk = chunk_de(pos);
    // Ce que la place gardait d'un ancien bloc s'efface toujours, froid suivi ou non : une glace
    // posée plus tard ne reprend pas une chaleur qui n'est pas la sienne (P4-m6).
    let suivi = froid_suivi();
    let entamee = suivi && pourcent < 100 && reserve_et_seuil(&nom).is_some();
    let Ok(existante) = GLACE.get_existing(host.attachments(), chunk) else {
        return;
    };
    // Rien à effacer ni à noter : pas de table posée sur le chunk (P4-m2), ou une table d'une
    // version plus récente du mod, à laquelle cette version ne touche pas.
    if (existante.is_none() && !entamee) || existante.as_ref().is_some_and(|c| c.inconnu.is_some()) {
        return;
    }
    let mut c = existante.unwrap_or_default();
    let mut change = c.absorbe.remove(&pos).is_some();
    if !suivi {
        if change {
            let _ = GLACE.set(host.attachments(), chunk, c);
        }
        return;
    }
    if pourcent < 100
        && c.absorbe.len() >= MAX_GLACES_PAR_CHUNK
        && let Some(ici) = level
    {
        let maintenant = ici.game_time(host).unwrap_or(0);
        let avant = c.absorbe.len();
        elaguer(host, ici, [pos[0] >> 4, pos[2] >> 4], &mut c, maintenant);
        change |= c.absorbe.len() != avant;
    }
    if pourcent < 100
        && let Some((reserve, seuil)) = reserve_et_seuil(&nom)
        && c.absorbe.len() < MAX_GLACES_PAR_CHUNK
    {
        let maintenant = crate::jeu::etat::GAME_TIME.load(std::sync::atomic::Ordering::Relaxed);
        c.absorbe.insert(pos, (absorbe_pour(pourcent, seuil), reserve, maintenant));
        change = true;
    }
    if change {
        let _ = GLACE.set(host.attachments(), chunk, c);
    }
}

/// La première fois qu'un joueur casse une glace sans pioche, le mod lui dit comment la récolter.
/// Une fois par joueur, gardé dans sa sauvegarde.
fn conseiller_la_pioche(host: &mut dyn ServerHost, joueur: PlayerRef) {
    use crate::jeu::etat::JOUEUR;
    let qui = Holder::Player(joueur.uuid());
    let Some(mut e) = crate::jeu::serveur::lire(host, &JOUEUR, qui) else {
        return;
    };
    if e.conseil_pioche {
        return;
    }
    // Le chat plutôt que la barre d'action : la leçon reste lisible une fois l'eau ou le vide vus.
    // Le conseil n'est noté donné que si la ligne est partie.
    let ligne = crate::jeu::eau::message("glace_conseil_pioche", vec![]);
    if joueur.tell(host, ligne) == Ok(true) {
        e.conseil_pioche = true;
        crate::jeu::serveur::ecrire(host, &JOUEUR, qui, e);
    }
}

/// L'outil porte-t-il le Toucher de soie ? Lu dans ses enchantements (`minecraft:enchantments`).
fn toucher_de_soie(outil: &ItemStack) -> bool {
    outil.components().is_some_and(|c| soie_dans(c.as_nbt()))
}

fn soie_dans(patch: &Compound) -> bool {
    matches!(patch.get(&"minecraft:enchantments".into()),
        Some(Tag::Compound(niveaux)) if niveaux.contains_key(&"minecraft:silk_touch".into()))
}

/// Blocs de glace fondus, sources gelées et notes perdues (file pleine), depuis le démarrage du
/// serveur.
pub fn comptes() -> Comptes {
    *verrou(&COMPTES)
}

/// Un bloc a été cassé : ce que la glace avait absorbé part avec lui.
pub fn oublier(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let chunk = chunk_de(pos);
    if let Ok(Some(mut c)) = GLACE.get_existing(host.attachments(), chunk)
        && c.absorbe.remove(&pos).is_some()
    {
        let _ = GLACE.set(host.attachments(), chunk, c);
    }
}

/// Le serveur s'arrête : la file visait ce monde-là.
pub fn oublier_le_monde() {
    FILE.vider();
    *verrou(&COMPTES) = Comptes::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_froid_restant_s_arrondit_a_la_dizaine_inferieure() {
        let seuil = 1000.0;
        assert_eq!(froid_restant(0, seuil), 100, "une glace intacte reste entière");
        assert_eq!(froid_restant(19, seuil), 100, "reprise aussitôt posée : rien de perdu");
        assert_eq!(froid_restant(20, seuil), 90, "au-delà de la reprise, la dizaine inférieure");
        assert_eq!(froid_restant(400, seuil), 60);
        assert_eq!(froid_restant(900, seuil), 10);
        assert_eq!(froid_restant(950, seuil), 0, "sous la dizaine, elle aurait fondu sur place");
        assert_eq!(froid_restant(5000, seuil), 0, "un réglage baissé ne la fait pas renaître");
        assert_eq!(froid_restant(400, 0.0), 100, "un seuil absurde ne change rien");
        assert_eq!(froid_restant(400, f32::NAN), 100);
    }

    #[test]
    fn une_glace_reposee_reprend_ce_qu_elle_avait_absorbe() {
        let seuil = 50e6;
        let absorbe = absorbe_pour(60, seuil);
        assert_eq!(absorbe, 20_000_000);
        assert_eq!(froid_restant(absorbe, seuil), 60, "l'aller-retour ne fait pas perdre une dizaine");
        assert_eq!(absorbe_pour(100, seuil), 0);
    }

    #[test]
    fn la_marque_de_l_objet_fait_l_aller_retour() {
        for p in [10, 50, 90] {
            assert_eq!(froid_du_patch(&marque_froid(p)), p);
        }
        // Une valeur hors bornes, ou une autre donnée, compte pour une glace entière.
        assert_eq!(froid_du_patch(&marque_froid(0)), 100);
        assert_eq!(froid_du_patch(&marque_froid(100)), 100);
        assert_eq!(froid_du_patch(&Compound::new()), 100);
    }

    #[test]
    fn les_trois_glaces_ont_une_reserve() {
        for nom in GLACES {
            assert!(reserve_et_seuil(nom).is_some(), "{nom}");
        }
        assert!(reserve_et_seuil("minecraft:stone").is_none());
    }

    #[test]
    fn la_barre_suit_le_froid_restant() {
        assert_eq!(largeur_barre(100), 13);
        assert_eq!(largeur_barre(50), 7);
        assert_eq!(largeur_barre(10), 1);
        assert_eq!(largeur_barre(0), 0);
    }

    #[test]
    fn le_toucher_de_soie_se_lit_dans_les_enchantements() {
        let mut niveaux = Compound::new();
        niveaux.insert("minecraft:silk_touch".into(), Tag::Int(1));
        let mut patch = Compound::new();
        patch.insert("minecraft:enchantments".into(), Tag::Compound(niveaux));
        assert!(soie_dans(&patch));
        assert!(!soie_dans(&Compound::new()));
        assert!(!soie_dans(&marque_froid(50)));
    }
}
