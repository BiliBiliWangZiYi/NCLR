//! La bouilloire et le chaudron sur le feu (lot B, 15/12/2026 ; cahier §9.3, §10 C et §11.2).
//!
//! La bouilloire (`realistic_survival:kettle`) garde son contenu dans l'état du bloc (`contenu` :
//! la provenance de son eau, `vide` ou `sel` ; `niveau`) : on y verse des bouteilles ou une gourde,
//! on y puise à la bouteille vide ou à la gourde, on prend le sel à main nue. Posée sur un feu de
//! camp allumé (ou un feu, de la lave, du magma), son eau douce bout en 30 s ; quatre eaux de mer y
//! laissent un sel en 60 s.
//!
//! Un chaudron d'eau posé sur le feu bout en deux minutes ; les bouteilles et les gourdes qu'on y
//! puise sont alors pures. L'eau de mer y reste salée. Le jeu ne garde pas la provenance de cette
//! eau : le mod la suit, par dimension, dans une pièce jointe du niveau (`etat::EAUX`), et en
//! mémoire pour répondre tout de suite au clic. Une eau versée à la bouteille, la pluie (eau pure,
//! qui croupit en deux jours) et un niveau qui monte autrement (seau : eau inconnue) changent ce
//! qu'il sait de l'eau.
//!
//! Le mod ne voit pas tous les blocs posés : une eau entre dans le suivi du feu quand on y verse,
//! ou qu'un bloc change sous elle ou à sa place (feu allumé, chaudron rempli). Seules les eaux qui
//! chauffent sont relues chaque seconde ; la pièce jointe n'est réécrite que quand une eau change
//! d'état (revue S12).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};

use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, Hand, Holder, Host, ItemKey, ItemStack, LevelRef, LivingRef,
    ParticleKey, ParticleOptions, PlayerRef, ServerHost, Text,
};

use crate::domaine::eau::{
    Bouilloire, Chaudron, EBULLITION_CHAUDRON, Geste, Situation, SOURCES_DE_CHALEUR, chauffe_l_eau, chauffer,
};
use crate::domaine::maladie::Provenance;
use crate::jeu::eau::{dire, est_bouteille_d_eau, message, module_actif, nom_de_l_eau, provenance_notee, son};
use crate::jeu::etat::{self, EAUX, EauxSurLeFeu, MAX_CHAUDRONS_SUIVIS, MAX_EAUX_SUR_LE_FEU, verrou};
use crate::jeu::file::FileParDimension;
use crate::jeu::gourde;
use crate::jeu::lecture::bloc_a;
use crate::jeu::serveur::{journal, journal_une_fois};

pub const BOUILLOIRE: &str = "realistic_survival:kettle";
pub const SEL: &str = "realistic_survival:salt";
const CHAUDRON_D_EAU: &str = "minecraft:water_cauldron";
const CHAUDRON_VIDE: &str = "minecraft:cauldron";

/// Les blocs et objets que ce module reconnaît, retenus à l'enregistrement : `block_changed`
/// compare des clés, sans lire de nom (il est appelé pour chaque bloc changé du monde).
struct Cles {
    chaleur: Vec<BlockKey>,
    chaudron_d_eau: BlockKey,
    chaudron_vide: BlockKey,
    bouilloire: BlockKey,
    sel: ItemKey,
    vapeur: ParticleKey,
}

static CLES: OnceLock<Cles> = OnceLock::new();

pub fn retenir(registrar: &mut dyn mod_api::Registrar) {
    let _ = CLES.set(Cles {
        // La liste des sources de chaleur est celle du domaine (revue F14).
        chaleur: SOURCES_DE_CHALEUR.iter().map(|n| registrar.block_key(n)).collect(),
        chaudron_d_eau: registrar.block_key(CHAUDRON_D_EAU),
        chaudron_vide: registrar.block_key(CHAUDRON_VIDE),
        bouilloire: registrar.block_key(BOUILLOIRE),
        sel: registrar.item_key(SEL),
        vapeur: registrar.particle_key("minecraft:cloud"),
    });
}

// ---------------------------------------------------------------- mémoire et pièce jointe

#[derive(Default)]
struct Dimension {
    /// La pièce jointe du niveau a été lue.
    chargee: bool,
    /// Un état a changé : la pièce jointe est à réécrire.
    change: bool,
    /// Le journal a déjà dit que la table était pleine.
    plein_dit: bool,
    eaux: EauxSurLeFeu,
}

impl Dimension {
    /// Pièce jointe d'une version plus récente du mod : rien n'est suivi ni réécrit (revue S11).
    fn figee(&self) -> bool {
        self.eaux.inconnu.is_some()
    }
}

static MEMOIRE: LazyLock<Mutex<HashMap<LevelRef, Dimension>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn memoire() -> MutexGuard<'static, HashMap<LevelRef, Dimension>> {
    verrou(&MEMOIRE)
}

/// Positions à relire au prochain passage : un bloc a changé sous elles ou à leur place.
static A_REGARDER: FileParDimension<[i32; 3]> = FileParDimension::new(256);
/// Niveaux montés par la pluie : position, niveau d'avant, niveau d'après.
static PLUIES: FileParDimension<([i32; 3], u8, u8)> = FileParDimension::new(256);

/// L'eau notée d'un chaudron, à jour (eau de pluie croupie) ; `None` : inconnue. L'eau de pluie
/// croupit selon le calendrier, où une nuit dormie compte (P5-B-m4) ; tant qu'il n'est pas lu,
/// elle reste telle qu'elle a été notée.
fn chaudron_note(level: LevelRef, pos: [i32; 3]) -> Option<Chaudron> {
    let c = memoire().get(&level)?.eaux.chaudrons.get(&pos).map(|(c, _)| *c)?;
    Some(etat::calendrier().map_or(c, |maintenant| c.a_jour(maintenant)))
}

/// La date d'une pluie tombée dans un chaudron : le calendrier, ou le temps du monde tant que le
/// calendrier n'est pas lu (les premières secondes du monde).
fn date_de_pluie(game_time: i64) -> i64 {
    etat::calendrier().unwrap_or(game_time)
}

/// Note l'eau d'un chaudron. Une eau inconnue n'est pas gardée (c'est ce que vaut un chaudron que
/// le mod ne suit pas). Table pleine : le chaudron le plus ancien d'un chunk déchargé laisse sa
/// place ; s'il n'y en a pas, le nouveau n'est pas suivi, et le journal le dit une fois.
fn noter_chaudron(host: &dyn Host, level: LevelRef, pos: [i32; 3], c: Chaudron, maintenant: i64) {
    let mut m = memoire();
    let d = m.entry(level).or_default();
    if d.figee() {
        return;
    }
    let avant = d.eaux.chaudrons.get(&pos).map(|(c, _)| *c);
    if c.provenance == Provenance::Inconnue {
        if d.eaux.chaudrons.remove(&pos).is_some() {
            d.change = true;
        }
        return;
    }
    if avant.is_none() && d.eaux.chaudrons.len() >= MAX_CHAUDRONS_SUIVIS {
        let vieux = d
            .eaux
            .chaudrons
            .iter()
            .filter(|(p, _)| !level.is_loaded(host, **p))
            .min_by_key(|(_, (_, vu))| *vu)
            .map(|(p, _)| *p);
        match vieux {
            Some(p) => {
                d.eaux.chaudrons.remove(&p);
            }
            None => {
                if !d.plein_dit {
                    d.plein_dit = true;
                    journal("trop de chaudrons suivis dans cette dimension : les suivants restent d'eau inconnue");
                }
                return;
            }
        }
    }
    d.eaux.chaudrons.insert(pos, (c, maintenant));
    if avant != Some(c) {
        d.change = true;
    }
}

/// L'eau entre dans le suivi du feu (chauffe à zéro). Table pleine : elle ne bout pas, et le
/// journal le dit une fois (revue F13).
fn mettre_au_feu(level: LevelRef, pos: [i32; 3]) {
    let mut m = memoire();
    let d = m.entry(level).or_default();
    if d.figee() || d.eaux.feu.contains_key(&pos) {
        return;
    }
    if d.eaux.feu.len() >= MAX_EAUX_SUR_LE_FEU {
        if !d.plein_dit {
            d.plein_dit = true;
            journal("trop d'eaux sur le feu dans cette dimension : les suivantes ne bouent pas");
        }
        return;
    }
    d.eaux.feu.insert(pos, 0.0);
    d.change = true;
}

fn retirer_du_feu(level: LevelRef, pos: [i32; 3]) {
    let mut m = memoire();
    if let Some(d) = m.get_mut(&level)
        && d.eaux.feu.remove(&pos).is_some()
    {
        d.change = true;
    }
}

fn oublier_la_position(level: LevelRef, pos: [i32; 3]) {
    retirer_du_feu(level, pos);
    let mut m = memoire();
    if let Some(d) = m.get_mut(&level)
        && d.eaux.chaudrons.remove(&pos).is_some()
    {
        d.change = true;
    }
}

/// Secondes de feu déjà reçues par cette eau, si elle chauffe.
fn chauffe(level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    memoire().get(&level)?.eaux.feu.get(&pos).copied()
}

/// La provenance d'une bouteille ou d'une gourde puisée dans ce chaudron (côté serveur : le client
/// ne connaît pas l'eau des chaudrons).
pub fn provenance_du_chaudron(level: LevelRef, pos: [i32; 3]) -> Provenance {
    chaudron_note(level, pos).map_or(Provenance::Inconnue, |c| c.provenance)
}

// ---------------------------------------------------------------- lecture des blocs

pub(crate) fn proprietes(texte: &str) -> HashMap<&str, &str> {
    texte
        .split_once('[')
        .map(|(_, p)| p.trim_end_matches(']'))
        .unwrap_or_default()
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .collect()
}

pub(crate) fn etat_texte(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    host.block_state_string(level.block_state(host, pos)?)
}

/// Le contenu d'une bouilloire, ou `None` si le bloc n'en est pas une.
pub fn bouilloire_a(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Bouilloire> {
    let t = etat_texte(host, level, pos)?;
    if t.split('[').next() != Some(BOUILLOIRE) {
        return None;
    }
    let p = proprietes(&t);
    Some(Bouilloire::lue(p.get("contenu").copied().unwrap_or("vide"), p.get("niveau").copied().unwrap_or("0")))
}

/// Le niveau d'eau d'un chaudron (0 pour un chaudron vide), ou `None` si le bloc n'en est pas un.
pub fn niveau_du_chaudron(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<u8> {
    let t = etat_texte(host, level, pos)?;
    match t.split('[').next()? {
        CHAUDRON_VIDE => Some(0),
        CHAUDRON_D_EAU => Some(proprietes(&t).get("level").and_then(|n| n.parse().ok()).unwrap_or(0).min(3)),
        _ => None,
    }
}

/// Le bloc sous `pos` fait-il bouillir l'eau ?
fn sur_le_feu(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    bloc_a(host, level, [pos[0], pos[1] - 1, pos[2]]).is_some_and(|b| chauffe_l_eau(&b.nom, b.allume))
}

pub(crate) fn poser(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nom: &str) -> bool {
    let Some(s) = host.block_state_id(nom) else { return false };
    level.set_block(host, pos, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS) == Ok(true)
}

fn ecrire_bouilloire(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], b: Bouilloire) -> bool {
    let (contenu, niveau) = b.proprietes();
    poser(host, level, pos, &format!("{BOUILLOIRE}[contenu={contenu},niveau={niveau}]"))
}

/// Retire `pris` niveaux d'un chaudron qui en a `niveau` (gourde remplie). Vrai si c'est fait.
pub fn puiser_au_chaudron(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], niveau: u8, pris: u8) -> bool {
    let reste = niveau.saturating_sub(pris);
    if reste == 0 {
        poser(host, level, pos, CHAUDRON_VIDE)
    } else {
        poser(host, level, pos, &format!("{CHAUDRON_D_EAU}[level={reste}]"))
    }
}

fn centre(pos: [i32; 3]) -> [f64; 3] {
    [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5]
}

// ---------------------------------------------------------------- clics

fn est(host: &dyn Host, stack: Option<&ItemStack>, id: &str) -> bool {
    stack.is_some_and(|s| s.item().id(host) == id)
}

/// Un clic à main nue qui regarde le bloc : la main droite, l'autre main vide aussi ; sinon le
/// clic de l'autre main garde son tour (revues F11, E4).
pub(crate) fn main_nue(host: &dyn Host, player: PlayerRef, main: Hand, stack: Option<&ItemStack>) -> bool {
    stack.is_none() && main == Hand::Main && LivingRef::new(player.entity()).hand_item(host, Hand::Off).is_none()
}

/// Ce que le clic fait sur ce bloc, la même réponse des deux côtés : vrai si le clic s'arrête là.
fn clic_retenu(host: &dyn Host, player: PlayerRef, level: LevelRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    if !module_actif() {
        return false;
    }
    if bouilloire_a(host, level, pos).is_some() {
        return main_nue(host, player, main, stack)
            || est(host, stack, "minecraft:glass_bottle")
            || stack.is_some_and(|s| est_bouteille_d_eau(host, s) || gourde::gourde_lue(host, s).is_some());
    }
    niveau_du_chaudron(host, level, pos).is_some_and(|n| n > 0) && main_nue(host, player, main, stack)
}

/// Côté client : le clic sur une bouilloire ou un chaudron s'arrête-t-il là ? Comme côté serveur :
/// le client ne commence pas à boire la bouteille ou la gourde.
pub fn clic_client(host: &dyn Host, player: PlayerRef, level: LevelRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    clic_retenu(host, player, level, main, pos, stack)
}

/// Clic droit sur un bloc côté serveur. Vrai si le clic s'arrête là ; une bouteille versée dans
/// un chaudron ou puisée est notée, et le jeu fait le reste.
pub fn clic(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    if !module_actif() {
        return false;
    }
    let Some(level) = player.level(host) else { return false };
    let retenu = clic_retenu(host, player, level, main, pos, stack);
    if let Some(b) = bouilloire_a(host, level, pos) {
        if retenu {
            clic_bouilloire(host, player, level, main, pos, stack, b);
        }
    } else if let Some(niveau) = niveau_du_chaudron(host, level, pos) {
        clic_chaudron(host, player, level, pos, stack, niveau, retenu);
    }
    retenu
}

/// Ce que dit la bouilloire : son contenu, et si elle chauffe ou qu'il faut la poser sur le feu.
fn decrire_bouilloire(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], b: Bouilloire) {
    let (cle, n) = b.description();
    let texte = message(cle, vec![Text::literal(n.to_string())]);
    let texte = match (b.a_chauffer(), chauffe(level, pos)) {
        (Some(duree), Some(s)) => message("eau_chauffe_encore", vec![texte, secondes(duree - s)]),
        (Some(_), None) if !sur_le_feu(host, level, pos) => message("bouilloire_hors_du_feu", vec![texte]),
        _ => texte,
    };
    let _ = player.action_bar(host, texte);
}

fn secondes(s: f32) -> Text {
    Text::literal(format!("{}", s.max(0.0).ceil() as i64))
}

/// L'eau versée ou puisée change : la chauffe repart de zéro, et l'eau va au feu si elle est
/// dessus et qu'il a à y faire (revue F4).
fn apres_changement(host: &dyn Host, level: LevelRef, pos: [i32; 3], a_chauffer: bool) {
    retirer_du_feu(level, pos);
    if a_chauffer && sur_le_feu(host, level, pos) {
        mettre_au_feu(level, pos);
    }
}

#[allow(clippy::too_many_arguments)]
fn clic_bouilloire(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    main: Hand,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
    b: Bouilloire,
) {
    let vivant = LivingRef::new(player.entity());
    let Some(s) = stack else {
        if b == Bouilloire::Sel {
            if ecrire_bouilloire(host, level, pos, Bouilloire::Vide)
                && let Some(c) = CLES.get()
            {
                let _ = player.give_stack(host, ItemStack::of(c.sel));
                dire(host, player, "bouilloire_sel_pris", vec![]);
            }
        } else {
            decrire_bouilloire(host, player, level, pos, b);
        }
        return;
    };
    let creatif = player.is_creative(host).unwrap_or(false);
    if est_bouteille_d_eau(host, s) {
        let p = provenance_notee(s).unwrap_or(Provenance::Inconnue);
        match b.verser(p, 1) {
            Ok((apres, _)) => {
                if ecrire_bouilloire(host, level, pos, apres) {
                    // Une bouteille de la pile est versée, une bouteille vide rendue ; en créatif,
                    // rien ne se vide (P5-B-m1, P5-B-m2).
                    if !creatif {
                        let _ = vivant.set_hand_item(host, main, s.clone().shrink(1));
                        if let Some(vide) = gourde::bouteille_vide() {
                            let _ = player.give_stack(host, vide);
                        }
                    }
                    son(host, player, "minecraft:item.bottle.empty");
                    apres_changement(host, level, pos, apres.a_chauffer().is_some());
                    decrire_bouilloire(host, player, level, pos, apres);
                }
            }
            Err(cle) => dire(host, player, cle, vec![]),
        }
    } else if s.item().id(host) == "minecraft:glass_bottle" {
        match b.puiser(1) {
            Some((p, _, apres)) => {
                if ecrire_bouilloire(host, level, pos, apres)
                    && let Some(pleine) = gourde::bouteille_d_eau(p)
                {
                    if !creatif {
                        let _ = vivant.set_hand_item(host, main, s.clone().shrink(1));
                    }
                    let _ = player.give_stack(host, pleine);
                    son(host, player, "minecraft:item.bottle.fill");
                    dire(host, player, "bouteille_remplie", vec![nom_de_l_eau(p)]);
                }
            }
            None => decrire_bouilloire(host, player, level, pos, b),
        }
    } else if let Some(g) = gourde::gourde_lue(host, s) {
        gourde_a_la_bouilloire(host, player, level, main, pos, s, g, b);
    }
}

/// La gourde à la bouilloire (revue E3) : accroupi, on y verse son eau ; sinon on y puise, si la
/// gourde est vide ou contient la même eau.
#[allow(clippy::too_many_arguments)]
fn gourde_a_la_bouilloire(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    main: Hand,
    pos: [i32; 3],
    s: &ItemStack,
    g: crate::domaine::eau::Gourde,
    b: Bouilloire,
) {
    if s.count() > 1 {
        dire(host, player, "gourde_pile", vec![]);
        return;
    }
    let vivant = LivingRef::new(player.entity());
    let accroupi = player.entity().is_shift_key_down(host).unwrap_or(false);
    if accroupi {
        let Some(p) = g.eau() else {
            dire(host, player, if g.est_vide() { "gourde_vide" } else { "bouilloire_eau_seule" }, vec![]);
            return;
        };
        match b.verser(p, g.gorgees) {
            Ok((apres, versees)) => {
                // En créatif, la gourde garde ses gorgées, comme la bouteille versée (P5-B-m1 ;
                // revue de la passe 5).
                let creatif = player.is_creative(host).unwrap_or(false);
                if ecrire_bouilloire(host, level, pos, apres)
                    && let Some(reste) = gourde::avec_gourde(s, if creatif { g } else { g.moins(versees) })
                {
                    let _ = vivant.set_hand_item(host, main, Some(reste));
                    son(host, player, "minecraft:item.bottle.empty");
                    apres_changement(host, level, pos, apres.a_chauffer().is_some());
                    decrire_bouilloire(host, player, level, pos, apres);
                }
            }
            Err(cle) => dire(host, player, cle, vec![]),
        }
        return;
    }
    let Bouilloire::Eau(p, _) = b else {
        decrire_bouilloire(host, player, level, pos, b);
        return;
    };
    if crate::domaine::eau::geste(g, Situation { source: Some(p), ..Situation::default() }) != Geste::Remplir(p) {
        dire(host, player, if g.est_pleine() { "gourde_pleine" } else { "gourde_autre_eau" }, vec![]);
        return;
    }
    let Some((p, pris, apres)) = b.puiser(g.capacite() - g.gorgees) else { return };
    let Ok(pleine) = g.verser(crate::domaine::eau::Contenu::Eau(p), pris) else { return };
    if ecrire_bouilloire(host, level, pos, apres)
        && let Some(nouvelle) = gourde::avec_gourde(s, pleine)
    {
        let _ = vivant.set_hand_item(host, main, Some(nouvelle));
        son(host, player, "minecraft:item.bottle.fill");
        dire(host, player, "gourde_remplie", vec![nom_de_l_eau(p)]);
        apres_changement(host, level, pos, apres.a_chauffer().is_some());
    }
}

fn clic_chaudron(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
    niveau: u8,
    retenu: bool,
) {
    let maintenant = etat::game_time();
    let note = chaudron_note(level, pos);
    let Some(s) = stack else {
        // Main nue : le chaudron dit son eau (revue E6).
        if retenu {
            let c = note.unwrap_or(Chaudron::inconnu(niveau));
            let texte = message(c.description(), vec![]);
            let texte = match (c.a_chauffer(), chauffe(level, pos)) {
                (true, Some(s)) => message("eau_chauffe_encore", vec![texte, secondes(EBULLITION_CHAUDRON - s)]),
                (true, None) if !sur_le_feu(host, level, pos) => message("chaudron_hors_du_feu", vec![texte]),
                _ => texte,
            };
            let _ = player.action_bar(host, texte);
        }
        return;
    };
    // Accroupi, un objet en main : le jeu ne se sert pas du chaudron (il passe à l'objet). Ni la
    // bouteille versée ni la bouteille remplie ne sont notées (P5-B-m2).
    if player.entity().is_shift_key_down(host).unwrap_or(false) {
        return;
    }
    if s.item().id(host) == "minecraft:glass_bottle" && niveau > 0 {
        // Le jeu remplit la bouteille ; elle reçoit au tick suivant l'eau du chaudron.
        let p = note.map_or(Provenance::Inconnue, |c| c.provenance);
        crate::jeu::eau::attendre_remplissage(host, player.uuid(), p, maintenant);
    } else if est_bouteille_d_eau(host, s) && niveau < 3 {
        // La bouteille versée : le niveau lu d'abord (pluie, seau depuis la dernière note), puis
        // l'eau ajoutée ; le jeu monte le niveau ensuite.
        let p = provenance_notee(s).unwrap_or(Provenance::Inconnue);
        let apres = note.unwrap_or(Chaudron::inconnu(niveau)).relu(niveau).ajout(p);
        noter_chaudron(host, level, pos, apres, maintenant);
        apres_changement(host, level, pos, apres.a_chauffer());
    }
}


/// Hook `block_changed` : une source de chaleur posée ou allumée sous une bouilloire ou un
/// chaudron d'eau, un chaudron rempli ou vidé, une bouilloire posée : la position est relue au
/// prochain passage, une fois. Appelé pour chaque bloc changé du monde : rien d'autre que des
/// comparaisons de clés et, sous une source de chaleur, la lecture du bloc au-dessus (revue F4).
pub fn bloc_change(level: &dyn mod_api::LevelHost, dimension: &str, pos: [i32; 3], nouveau: BlockState) {
    let Some(c) = CLES.get() else { return };
    let bloc = nouveau.block();
    let eau = |b: BlockKey| b == c.chaudron_d_eau || b == c.bouilloire;
    if c.chaleur.contains(&bloc) {
        let dessus = [pos[0], pos[1] + 1, pos[2]];
        if level.block_state(dessus).is_some_and(|s| eau(s.block())) {
            A_REGARDER.pousser_une_fois(dimension, dessus);
        }
    } else if eau(bloc) || bloc == c.chaudron_vide {
        A_REGARDER.pousser_une_fois(dimension, pos);
    }
}

/// Hook `cauldron_level_changed` : la pluie remplit un chaudron. Le nom de la raison n'est pas
/// fixé par l'API ; une raison qui nomme la pluie ou le remplissage naturel compte.
pub fn niveau_change(dimension: &str, pos: [i32; 3], avant: i32, apres: i32, raison: &str) {
    if module_actif() && par_la_pluie(raison, avant, apres) {
        PLUIES.pousser(dimension, (pos, avant.clamp(0, 3) as u8, apres.clamp(0, 3) as u8));
    }
}

fn par_la_pluie(raison: &str, avant: i32, apres: i32) -> bool {
    let r = raison.to_ascii_lowercase();
    apres > avant && (r.contains("rain") || r.contains("precipitation") || r.contains("weather"))
}

// ---------------------------------------------------------------- chaque seconde

/// Au tic du niveau `ici`, une fois par seconde : les eaux sur le feu chauffent, bouent, laissent
/// leur sel ; celles qui ne sont plus sur le feu en sortent.
pub fn appliquer(host: &mut dyn ServerHost, ici: LevelRef) {
    let Some(t) = ici.game_time(host) else { return };
    if t % 20 != 0 || !module_actif() {
        return;
    }
    let charger = !memoire().get(&ici).is_some_and(|d| d.chargee);
    if charger {
        // Une lecture qui échoue n'est pas une table vide : rien n'est écrit tant qu'elle n'a pas
        // réussi, et elle est retentée à la seconde suivante (P5-B-M2).
        let gardees = match EAUX.get(host.attachments(), Holder::Level) {
            Ok(g) => g,
            Err(e) => {
                journal_une_fois("eaux illisibles", &format!("la pièce jointe des eaux sur le feu ne se lit pas ({e:?}) : on réessaie"));
                return;
            }
        };
        let mut m = memoire();
        let d = m.entry(ici).or_default();
        d.chargee = true;
        if gardees.inconnu.is_some() {
            journal("eaux sur le feu d'une version plus récente du mod : rien n'est suivi dans cette dimension");
            d.eaux = gardees;
        } else {
            for (pos, c) in gardees.chaudrons {
                if d.eaux.chaudrons.len() >= MAX_CHAUDRONS_SUIVIS {
                    break;
                }
                d.eaux.chaudrons.entry(pos).or_insert(c);
            }
            for (pos, s) in gardees.feu {
                if d.eaux.feu.len() >= MAX_EAUX_SUR_LE_FEU {
                    break;
                }
                d.eaux.feu.entry(pos).or_insert(s);
            }
        }
    }
    let pluies = PLUIES.prendre_pour(host, ici);
    let a_regarder = A_REGARDER.prendre_pour(host, ici);
    if memoire().get(&ici).is_some_and(|d| d.figee()) {
        return;
    }
    // La pluie d'abord : le niveau qu'elle a monté ne compte pas comme une eau inconnue.
    for (pos, avant, apres) in pluies {
        let c = chaudron_note(ici, pos).unwrap_or(Chaudron::inconnu(avant)).pluie(apres, date_de_pluie(t));
        noter_chaudron(host, ici, pos, c, t);
    }
    // Une position relue : son eau entre au feu ou en sort, le niveau d'un chaudron est relu.
    for pos in a_regarder {
        regarder(host, ici, pos, t);
    }
    chauffer_les_eaux(host, ici, t);
    let a_ecrire = {
        let mut m = memoire();
        match m.get_mut(&ici) {
            Some(d) if d.change => {
                d.change = false;
                Some(d.eaux.clone())
            }
            _ => None,
        }
    };
    if let Some(e) = a_ecrire {
        let _ = EAUX.set(host.attachments(), Holder::Level, e);
    }
}

fn regarder(host: &mut dyn ServerHost, ici: LevelRef, pos: [i32; 3], t: i64) {
    let feu = sur_le_feu(host, ici, pos);
    if let Some(b) = bouilloire_a(host, ici, pos) {
        if feu && b.a_chauffer().is_some() {
            mettre_au_feu(ici, pos);
        }
        return;
    }
    match niveau_du_chaudron(host, ici, pos) {
        Some(n) if n > 0 => {
            let note = chaudron_note(ici, pos);
            if let Some(c) = note {
                noter_chaudron(host, ici, pos, c.relu(n), t);
            }
            let c = note.map_or(Chaudron::inconnu(n), |c| c.relu(n));
            if feu && c.a_chauffer() {
                mettre_au_feu(ici, pos);
            }
        }
        // Chaudron vidé, bouilloire cassée : l'eau est partie.
        Some(_) | None => {
            if ici.is_loaded(host, pos) {
                oublier_la_position(ici, pos);
            }
        }
    }
}

fn chauffer_les_eaux(host: &mut dyn ServerHost, ici: LevelRef, t: i64) {
    let au_feu: Vec<([i32; 3], f32)> =
        memoire().get(&ici).map(|d| d.eaux.feu.iter().map(|(p, s)| (*p, *s)).collect()).unwrap_or_default();
    let mut vapeur = Vec::new();
    for (pos, s) in au_feu {
        if !ici.is_loaded(host, pos) {
            continue;
        }
        let feu = sur_le_feu(host, ici, pos);
        let s = chauffer(s, 1.0);
        if let Some(b) = bouilloire_a(host, ici, pos) {
            if b.a_chauffer().is_none() || !feu {
                retirer_du_feu(ici, pos);
                continue;
            }
            vapeur.push(pos);
            match b.apres_chauffe(s) {
                Some(apres) => {
                    if ecrire_bouilloire(host, ici, pos, apres) {
                        bout(host, ici, pos);
                    }
                    retirer_du_feu(ici, pos);
                }
                None => garder_la_chauffe(ici, pos, s),
            }
            continue;
        }
        match niveau_du_chaudron(host, ici, pos) {
            Some(n) if n > 0 => {
                let c = chaudron_note(ici, pos).map_or(Chaudron::inconnu(n), |c| c.relu(n));
                if !feu || !c.a_chauffer() {
                    retirer_du_feu(ici, pos);
                    continue;
                }
                vapeur.push(pos);
                if s >= EBULLITION_CHAUDRON {
                    // Bouillie, l'eau sort du suivi du feu ; le chaudron garde son eau (revue F13).
                    noter_chaudron(host, ici, pos, c.bouilli(), t);
                    retirer_du_feu(ici, pos);
                    bout(host, ici, pos);
                } else {
                    garder_la_chauffe(ici, pos, s);
                }
            }
            _ => oublier_la_position(ici, pos),
        }
    }
    // Un panache de vapeur au-dessus de l'eau qui chauffe (cahier §9.3).
    if let Some(c) = CLES.get()
        && !vapeur.is_empty()
    {
        let points: Vec<[f64; 3]> = vapeur.iter().map(|p| [p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5]).collect();
        let _ = ici.send_particles_at(host, &ParticleOptions::simple(c.vapeur), None, &points, [0.15, 0.1, 0.15], 0.01, 2);
    }
}

/// La chauffe d'une eau, gardée en mémoire seulement : la pièce jointe n'est pas réécrite pour
/// une seconde de plus (revue S12).
fn garder_la_chauffe(ici: LevelRef, pos: [i32; 3], s: f32) {
    if let Some(d) = memoire().get_mut(&ici)
        && let Some(x) = d.eaux.feu.get_mut(&pos)
    {
        *x = s;
    }
}

/// L'eau a bouilli : un sifflement de vapeur (revue E6).
fn bout(host: &mut dyn ServerHost, ici: LevelRef, pos: [i32; 3]) {
    let _ = ici.play_sound(host, "minecraft:block.fire.extinguish", centre(pos), mod_api::SoundSource::Blocks, 0.5, 1.4);
}

/// Le serveur s'arrête : la mémoire et les files visaient ce monde-là.
pub fn oublier_le_monde() {
    memoire().clear();
    A_REGARDER.vider();
    PLUIES.vider();
}

/// La clé de l'infobulle de la bouilloire, du sel gemme et du sel.
pub fn infobulle(id: &str) -> Option<&'static str> {
    Some(match id {
        BOUILLOIRE => "kettle",
        "realistic_survival:rock_salt_ore" => "rock_salt_ore",
        SEL => "salt",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_proprietes_d_un_etat_se_lisent() {
        let p = proprietes("realistic_survival:kettle[contenu=lac,niveau=3]");
        assert_eq!(p.get("contenu"), Some(&"lac"));
        assert_eq!(p.get("niveau"), Some(&"3"));
        assert!(proprietes("minecraft:cauldron").is_empty());
    }

    #[test]
    fn seule_la_pluie_compte_pour_l_eau_de_pluie() {
        assert!(par_la_pluie("precipitation", 0, 1));
        assert!(par_la_pluie("RAIN", 1, 2));
        assert!(!par_la_pluie("rain", 2, 1));
        assert!(!par_la_pluie("extinguish", 0, 1));
        assert!(!par_la_pluie("dripstone", 0, 1));
    }
}
