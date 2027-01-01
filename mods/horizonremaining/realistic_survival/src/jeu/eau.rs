//! L'eau des bouteilles (§9.2 et §9.3) : la provenance est notée sur la bouteille au remplissage,
//! l'eau se fait bouillir sur un feu de camp allumé.
//!
//! Une bouteille remplie se reconnaît après coup : au clic droit avec une bouteille vide, le mod
//! repère l'eau de source visée et compte les bouteilles ; au tick suivant, si une bouteille vide a
//! servi, la seule bouteille d'eau nouvelle reçoit sa provenance. Une bouteille sans provenance
//! (coffre, chaudron, faite avant le mod) reçoit « origine inconnue » quand le joueur la prend en
//! main, et compte comme de l'eau de lac.
//!
//! Limite admise : la marque n'est pas signée. Un joueur en créatif ou une commande `/give` peut
//! fabriquer une bouteille marquée « bouillie » ; le serveur ne s'en défend pas (revue C8).

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::{
    Compound, Hand, Host, HostTransaction, ItemPlace, ItemStack, LevelRef, PlayerRef, ServerHost,
    Tag, Text,
};

use crate::domaine::maladie::{Provenance, provenance_du_lieu};
use crate::jeu::lecture::bloc_a;

/// Clé de la provenance dans les données de la bouteille (`minecraft:custom_data`).
const CLE: &str = "realistic_survival:eau";
/// Portée d'un remplissage, en blocs (celle du bras).
const PORTEE: f64 = 5.0;
/// Emplacements de l'inventaire d'un joueur : la barre et le sac (0 à 35), puis la main gauche.
const EMPLACEMENTS: [i32; 37] = {
    let mut t = [0i32; 37];
    let mut i = 0;
    while i < 36 {
        t[i] = i as i32;
        i += 1;
    }
    t[36] = -106;
    t
};
/// Un remplissage attendu est oublié après ce nombre de ticks.
const ATTENTE_MAX: i64 = 40;
/// Deux clics d'un même joueur à moins de tant de ticks : le second n'est pas regardé (un client
/// qui envoie des clics en rafale ne fait pas lire le monde à chaque fois).
const ECART_CLICS: i64 = 4;
/// Ligne ajoutée sous la provenance d'une eau à rendre potable (revue E1).
const COMMENT_BOUILLIR: &str =
    "Une minute sur un feu de camp allumé, ou bouilloire, chaudron sur le feu, filtre à charbon";

/// Lignes que le mod posait avant, retirées comme les siennes quand une bouteille est marquée de nouveau.
const ANCIENNES_LIGNES: [&str; 5] = [
    // Libellé de l'eau potable avant l'eau de pluie (revue du lot B).
    "Eau potable : bouillie ou filtrée",
    // Ligne d'une eau à faire bouillir avant la bouilloire et le filtre (lot B, revue E1).
    "Posez-la sur un feu de camp allumé : elle bout en une minute",
    "Clic droit sur un feu de camp allumé pour la faire bouillir",
    "Faites-la bouillir : une minute sur un feu de camp, vingt secondes au four",
    // Libellé de l'eau pure avant le filtre à charbon (lot B).
    "Eau bouillie : saine",
];

/// Temps d'ébullition sur un feu de camp allumé, en ticks (Kolann, 13/12/2026 : l'eau ne doit pas
/// bouillir d'un clic, on la pose sur le feu et on la laisse se purifier).
pub const EBULLITION_TICKS: u32 = 1200;

struct Attente {
    depuis: i64,
    provenance: Provenance,
    /// Emplacements qui portaient déjà une bouteille d'eau sans provenance au moment du clic.
    deja: HashSet<i32>,
    /// Bouteilles vides portées au moment du clic.
    vides: u32,
}

static ATTENTES: LazyLock<Mutex<HashMap<u128, Attente>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Dernier clic avec une bouteille vide, par joueur : la cadence se contrôle avant toute lecture du
/// monde, que le clic vise de l'eau ou non, et survit au remplissage (G-C2).
static DERNIERS_CLICS: LazyLock<Mutex<HashMap<u128, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn derniers_clics() -> MutexGuard<'static, HashMap<u128, i64>> {
    crate::jeu::etat::verrou(&DERNIERS_CLICS)
}

/// Le module hydratation est-il allumé ? Coupé, le mod ne touche plus à l'eau (G-F5). Partagé
/// par les gourdes et la bouilloire (revue F14).
pub(crate) fn module_actif() -> bool {
    crate::jeu::etat::reglages().modules.hydratation
}

// ---------------------------------------------------------------- partagé avec le lot B

/// Un message du mod, par sa clé : le texte, en français et en anglais, est dans les fichiers de
/// langue que `outils/contenu.py` écrit (revue E15).
pub(crate) fn message(cle: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("message.realistic_survival.{cle}"), args)
}

/// Le nom d'une eau, traduit (« Eau de lac : à faire bouillir »).
pub(crate) fn nom_de_l_eau(p: Provenance) -> Text {
    Text::translate(format!("eau.realistic_survival.{}", p.code()), vec![])
}

/// Un message au-dessus de la barre d'objets.
pub(crate) fn dire(host: &mut dyn ServerHost, player: PlayerRef, cle: &str, args: Vec<Text>) {
    let _ = player.action_bar(host, message(cle, args));
}

/// Un message gardé dans la discussion, pour ce qui doit se relire (un champ mort la nuit).
pub(crate) fn ecrire(host: &mut dyn ServerHost, player: PlayerRef, cle: &str, args: Vec<Text>) {
    let _ = player.tell(host, message(cle, args));
}

/// Un son joué au joueur, entendu autour de lui.
pub(crate) fn son(host: &mut dyn ServerHost, player: PlayerRef, son: &str) {
    let _ = player.entity().play_sound(host, son, 1.0, 1.0);
}

/// Les données de l'objet (`minecraft:custom_data`) changées par `f`, les autres gardées : la seule
/// réécriture des données d'une gourde ou d'une boisson (revue F14).
pub(crate) fn donnees_changees(stack: &ItemStack, f: impl FnOnce(&mut Compound)) -> Option<ItemStack> {
    let mut d = match composant(stack, "minecraft:custom_data") {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    f(&mut d);
    let mut s = stack.clone();
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(d));
    s.apply_components(&patch).ok()?;
    Some(s)
}

/// Remplace l'objet d'un emplacement. Vrai si c'est fait.
pub(crate) fn remplacer(host: &mut dyn ServerHost, place: &ItemPlace, nouveau: ItemStack) -> bool {
    host.transaction(|h, tx| if place.edit(h, tx, |s| *s = nouveau) { Ok(()) } else { Err(()) })
        .is_ok()
}

/// Le verrou, même empoisonné par une panique ailleurs : la table reste utilisable.
fn attentes() -> MutexGuard<'static, HashMap<u128, Attente>> {
    crate::jeu::etat::verrou(&ATTENTES)
}

pub(crate) fn composant<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

pub(crate) fn est_bouteille_d_eau(host: &dyn Host, stack: &ItemStack) -> bool {
    if stack.item().id(host) != "minecraft:potion" {
        return false;
    }
    match composant(stack, "minecraft:potion_contents") {
        // Sans contenu écrit, la bouteille du jeu de base est de l'eau.
        None => true,
        Some(Tag::String(s)) => s.to_string_lossy() == "minecraft:water",
        Some(Tag::Compound(c)) => match c.get(&"potion".into()) {
            Some(Tag::String(s)) => s.to_string_lossy() == "minecraft:water",
            // Une couleur ou des effets sans potion nommée : ce n'est pas de l'eau.
            None => c.is_empty(),
            _ => false,
        },
        _ => false,
    }
}

/// La provenance notée sur une bouteille, s'il y en a une.
pub(crate) fn provenance_notee(stack: &ItemStack) -> Option<Provenance> {
    let Some(Tag::Compound(data)) = composant(stack, "minecraft:custom_data") else {
        return None;
    };
    match data.get(&CLE.into())? {
        Tag::String(s) => Provenance::depuis_code(&s.to_string_lossy()),
        _ => None,
    }
}

/// L'eau d'un objet bu : `None` si ce n'est pas une bouteille d'eau. Sans provenance, origine inconnue.
pub fn eau_bue(host: &dyn Host, stack: &ItemStack) -> Option<Provenance> {
    est_bouteille_d_eau(host, stack)
        .then(|| provenance_notee(stack).unwrap_or(Provenance::Inconnue))
}

/// Une ligne de description traduite, en NBT de composant texte : grise, ou rouge pour une eau
/// dangereuse, sans l'italique que le jeu donne par défaut à la description.
fn ligne_traduite(cle: &str, rouge: bool) -> Tag {
    let mut c = Compound::new();
    c.insert("translate".into(), Tag::String(cle.into()));
    c.insert(
        "color".into(),
        Tag::String(if rouge { "red" } else { "gray" }.into()),
    );
    c.insert("italic".into(), Tag::Byte(0));
    Tag::Compound(c)
}

/// Ancienne forme littérale (en français) d'une ligne de description, gardée pour retirer les
/// anciennes lignes du mod lors d'une mise à jour de bouteille.
fn ligne_ancienne(texte: &str, rouge: bool) -> Tag {
    let mut c = Compound::new();
    c.insert("text".into(), Tag::String(texte.into()));
    c.insert(
        "color".into(),
        Tag::String(if rouge { "red" } else { "gray" }.into()),
    );
    c.insert("italic".into(), Tag::Byte(0));
    Tag::Compound(c)
}

/// Les clés de traduction des lignes de description d'une provenance, et si chacune est rouge.
fn cles_lore(p: Provenance) -> Vec<(String, bool)> {
    let mut l = vec![(format!("eau.realistic_survival.{}", p.code()), p.dangereuse())];
    if p.se_fait_bouillir() {
        l.push(("eau.realistic_survival.comment_bouillir".to_string(), false));
    }
    l
}

/// Anciennes lignes littérales françaises d'une provenance (pour nettoyage des sauvegardes existantes).
fn anciennes_lignes_de(p: Provenance) -> Vec<Tag> {
    let mut l = vec![ligne_ancienne(p.libelle(), p.dangereuse())];
    if p.se_fait_bouillir() {
        l.push(ligne_ancienne(COMMENT_BOUILLIR, false));
    }
    l
}

/// Les lignes de description que le mod pose pour une provenance (traduites côté client).
fn lignes(p: Provenance) -> Vec<Tag> {
    cles_lore(p)
        .into_iter()
        .map(|(cle, rouge)| ligne_traduite(&cle, rouge))
        .collect()
}

/// Cache dédoublonné des anciens lores littéraux français du mod (C-M1 / F-o1 : 0 allocation au tick).
static ANCIENS_LORES: LazyLock<Vec<Tag>> = LazyLock::new(|| {
    let mut v = Vec::new();
    for p in Provenance::TOUTES {
        for tag in anciennes_lignes_de(p) {
            if !v.contains(&tag) {
                v.push(tag);
            }
        }
    }
    for t in ANCIENNES_LIGNES {
        let tag = ligne_ancienne(t, false);
        if !v.contains(&tag) {
            v.push(tag);
        }
    }
    v
});

/// Cache dédoublonné de tous les lores (traduits et anciens) reconnus comme appartenant au mod.
static LORES_DU_MOD: LazyLock<Vec<Tag>> = LazyLock::new(|| {
    let mut v = Vec::new();
    for p in Provenance::TOUTES {
        for tag in lignes(p) {
            if !v.contains(&tag) {
                v.push(tag);
            }
        }
    }
    for tag in ANCIENS_LORES.iter() {
        if !v.contains(tag) {
            v.push(tag.clone());
        }
    }
    v
});

/// Vrai si le lore contient encore une ancienne ligne française littérale du mod.
fn lore_contient_ancien(lore: &[Tag]) -> bool {
    let cle_text = "text".into();
    lore.iter().any(|l| {
        matches!(l, Tag::Compound(c) if c.contains_key(&cle_text)) && ANCIENS_LORES.contains(l)
    })
}

/// Vrai si la bouteille porte encore une ancienne ligne française littérale du mod.
fn a_ancien_lore(stack: &ItemStack) -> bool {
    let Some(Tag::List(lore)) = composant(stack, "minecraft:lore") else { return false };
    lore_contient_ancien(lore)
}

/// Construit la liste `minecraft:lore` d'une bouteille de provenance `p`, en retirant toutes les
/// anciennes ou actuelles lignes du mod et en préservant jusqu'à `LIGNES_MAX` lignes tierces.
fn construire_lore(p: Provenance, existant: Option<&[Tag]>) -> Vec<Tag> {
    let mut lore = lignes(p);
    if let Some(autres) = existant {
        lore.extend(
            autres
                .iter()
                .filter(|l| !LORES_DU_MOD.contains(l))
                .take(LIGNES_MAX)
                .cloned(),
        );
    }
    lore
}

/// Au plus tant de lignes de description gardées d'une bouteille (le jeu en lit 256).
const LIGNES_MAX: usize = 64;

/// La bouteille marquée d'une provenance : donnée cachée et lignes de description. Le nom donné à
/// l'enclume et les lignes posées par d'autres restent en place ; seules les lignes du mod changent.
pub(crate) fn marquee(stack: &ItemStack, p: Provenance) -> Option<ItemStack> {
    let mut s = stack.clone();
    let mut data = match composant(stack, "minecraft:custom_data") {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    data.insert(CLE.into(), Tag::String(p.code().into()));
    let existant = match composant(stack, "minecraft:lore") {
        Some(Tag::List(autres)) => Some(autres.as_slice()),
        _ => None,
    };
    let lore = construire_lore(p, existant);
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    patch.insert("minecraft:lore".into(), Tag::List(lore));
    s.apply_components(&patch).ok()?;
    Some(s)
}

/// Remplace la bouteille d'un emplacement par la même, marquée. Vrai si c'est fait.
fn marquer(host: &mut dyn ServerHost, place: &ItemPlace, p: Provenance) -> bool {
    let Some(stack) = place.stack(host) else {
        return false;
    };
    let Some(nouvelle) = marquee(&stack, p) else {
        return false;
    };
    remplacer(host, place, nouvelle)
}

/// L'eau de source que le joueur vise, s'il en vise à portée de bras (le jeu ne remplit une
/// bouteille qu'à une source : l'eau qui coule devant est traversée).
pub(crate) fn eau_visee(host: &dyn Host, player: PlayerRef, level: LevelRef) -> Option<Provenance> {
    let entite = player.entity();
    let oeil = entite.eye_position(host)?;
    let regard = entite.view_vector(host)?;
    if !regard.iter().chain(oeil.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let mut dernier = None;
    for k in 0..=(PORTEE * 5.0) as i32 {
        let d = k as f64 / 5.0;
        let pos = [0, 1, 2].map(|a| (oeil[a] + regard[a] * d).floor() as i32);
        if dernier == Some(pos) {
            continue;
        }
        dernier = Some(pos);
        let info = bloc_a(host, level, pos)?;
        // L'eau se reconnaît à son fluide : algues, herbes marines et blocs gorgés d'eau comptent,
        // comme pour le jeu qui y remplit la bouteille (G-F7).
        let fluide = level.fluid_state(host, pos).filter(|f| !f.is_empty());
        // L'eau de mer du mod se reconnaît à son fluide, où qu'elle soit (un seau versé loin de
        // la mer reste salé).
        let id = fluide.map(|f| f.fluid.id(host));
        if fluide.is_some_and(|f| f.is_source())
            && id.as_deref().is_some_and(crate::jeu::mer::est_eau_de_mer)
        {
            return Some(Provenance::Mer);
        }
        // Le jeu s'arrête à la première source, quel qu'en soit le fluide : une source de lave
        // cache l'eau qui est derrière.
        if fluide.is_some_and(|f| f.is_source()) && id.as_deref() != Some("minecraft:water") {
            return None;
        }
        let fluide = fluide.filter(|_| id.as_deref() == Some("minecraft:water"));
        if let Some(f) = fluide {
            if !f.is_source() {
                continue;
            }
            let biome = level.biome_at(host, pos).unwrap_or_default();
            let ciel = level
                .can_see_sky(host, [pos[0], pos[1] + 1, pos[2]])
                .unwrap_or(false);
            let courante = level
                .fluid_flow(host, pos)
                .map(|v| v.x.abs() + v.y.abs() + v.z.abs() > 1e-3)
                .unwrap_or(false);
            return Some(provenance_du_lieu(&biome, ciel, pos[1], courante));
        }
        if !info.passable {
            return None;
        }
    }
    None
}

/// Les emplacements qui portent une bouteille d'eau sans provenance, et le nombre de bouteilles vides.
fn inventaire(host: &mut dyn ServerHost, uuid: u128) -> (HashSet<i32>, u32) {
    let mut sans = HashSet::new();
    let mut vides = 0;
    for slot in EMPLACEMENTS {
        let Some(s) = (ItemPlace::PlayerSlot { player: uuid, slot }).stack(host) else {
            continue;
        };
        if s.item().id(host) == "minecraft:glass_bottle" {
            vides += s.count();
        } else if est_bouteille_d_eau(host, &s) && provenance_notee(&s).is_none() {
            sans.insert(slot);
        }
    }
    (sans, vides)
}

/// Clic droit avec un objet : une bouteille vide tournée vers de l'eau annonce un remplissage.
pub fn clic_objet(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack, game_time: i64) {
    if stack.item().id(host) != "minecraft:glass_bottle" {
        return;
    }
    if !module_actif() {
        return;
    }
    let uuid = player.uuid();
    // Même anti-rebond que la serviette (revue du lot A1, F6).
    if !crate::jeu::contenu::accepte(&mut derniers_clics(), uuid, game_time, ECART_CLICS) {
        return;
    }
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(provenance) = eau_visee(host, player, level) else {
        return;
    };
    attendre_remplissage(host, uuid, provenance, game_time);
}

/// Une bouteille vide va se remplir d'une eau de cette provenance (source visée, chaudron) : au
/// tick suivant, la seule bouteille d'eau nouvelle la reçoit (`apres_remplissage`).
pub(crate) fn attendre_remplissage(host: &mut dyn ServerHost, uuid: u128, provenance: Provenance, game_time: i64) {
    let (deja, vides) = inventaire(host, uuid);
    // Une entrée par joueur au plus : la table ne grossit pas.
    attentes().insert(
        uuid,
        Attente {
            depuis: game_time,
            provenance,
            deja,
            vides,
        },
    );
}

/// Chaque tick du joueur : la bouteille remplie depuis le clic reçoit sa provenance. Une seule, et
/// seulement si une bouteille vide a bien servi : une bouteille qui arrive d'un coffre au même
/// moment n'est pas marquée de l'eau visée.
pub fn apres_remplissage(host: &mut dyn ServerHost, player: PlayerRef, game_time: i64) {
    let uuid = player.uuid();
    let attente = {
        let mut a = attentes();
        match a.get(&uuid) {
            None => return,
            Some(x) if game_time <= x.depuis => return,
            Some(_) => a.remove(&uuid),
        }
    };
    let Some(attente) = attente else { return };
    if game_time - attente.depuis > ATTENTE_MAX {
        return;
    }
    let (sans, vides) = inventaire(host, uuid);
    if vides + 1 != attente.vides {
        return;
    }
    let mut nouvelles: Vec<i32> = sans.difference(&attente.deja).copied().collect();
    if nouvelles.len() == 1
        && let Some(slot) = nouvelles.pop()
    {
        marquer(
            host,
            &ItemPlace::PlayerSlot { player: uuid, slot },
            attente.provenance,
        );
    }
}

/// Chaque seconde : une bouteille d'eau sans provenance tenue en main est marquée « origine
/// inconnue », pour que le joueur sache qu'elle est à faire bouillir. Rien pendant un remplissage.
pub fn etiqueter_en_main(host: &mut dyn ServerHost, player: PlayerRef) {
    if !module_actif() {
        return;
    }
    let uuid = player.uuid();
    if attentes().contains_key(&uuid) {
        return;
    }
    for hand in Hand::BOTH {
        let place = ItemPlace::PlayerHand { player: uuid, hand };
        if let Some(s) = place.stack(host)
            && est_bouteille_d_eau(host, &s)
        {
            match provenance_notee(&s) {
                None => {
                    marquer(host, &place, Provenance::Inconnue);
                }
                // Migration transparente des anciennes bouteilles (lore français en dur -> clé traduite).
                Some(p) if a_ancien_lore(&s) => {
                    marquer(host, &place, p);
                }
                Some(_) => {}
            }
        }
    }
}

/// Ce que fait un clic droit avec cet objet sur ce bloc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feu {
    /// Rien à voir avec l'eau.
    Rien,
    /// Une eau à faire bouillir : le jeu la pose sur le feu de camp, qui la fait bouillir comme il
    /// cuit un aliment (recettes de `recettes_du_feu`). Le joueur apprend ce qui va se passer (clé
    /// de message).
    Pose(&'static str),
    /// Le feu n'en fera rien : le clic s'arrête et le joueur apprend pourquoi, sans quoi il boirait
    /// sa bouteille ou sa gourde (revue F8).
    Refus(&'static str),
}

/// La même réponse côté client et côté serveur : le client ne commence pas à boire une bouteille
/// d'eau de mer tendue vers le feu.
pub fn sur_le_feu(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> Feu {
    let Some(stack) = stack else { return Feu::Rien };
    if !module_actif() {
        return Feu::Rien;
    }
    let Some(bloc) = bloc_a(host, level, pos) else {
        return Feu::Rien;
    };
    let ame = match &*bloc.nom {
        "minecraft:campfire" => false,
        "minecraft:soul_campfire" => true,
        _ => return Feu::Rien,
    };
    // Une bouteille d'eau, ou une gourde (lot B) : même feu, même refus.
    let (eau, gourde) = if est_bouteille_d_eau(host, stack) {
        (provenance_notee(stack).unwrap_or(Provenance::Inconnue), false)
    } else if let Some(g) = crate::jeu::gourde::gourde_lue(host, stack) {
        match g.eau() {
            Some(p) => (p, true),
            None if g.est_vide() => return Feu::Rien,
            None => return Feu::Refus("feu_boisson"),
        }
    } else {
        return Feu::Rien;
    };
    match eau {
        Provenance::Pure => Feu::Refus("feu_deja_potable"),
        Provenance::Mer => Feu::Refus("feu_mer"),
        // Le feu des âmes est une source froide dans tout le mod (G-F7).
        _ if ame => Feu::Refus("feu_ame"),
        // Le feu ne prend que ce qu'une recette reconnaît (revue F7).
        _ if gourde && !crate::jeu::gourde::reconnue_par_le_feu(host, stack) => Feu::Refus("feu_gourde_inconnue"),
        _ if !bloc.allume => Feu::Pose("feu_eteint"),
        _ if gourde => Feu::Pose("feu_chauffe_gourde"),
        _ => Feu::Pose("feu_chauffe_bouteille"),
    }
}

/// Places d'un feu de camp (`CampfireBlockEntity`).
const PLACES_DU_FEU: usize = 4;

/// Le feu de camp en `pos` a-t-il ses quatre places prises ? Lu dans les données de son bloc
/// (`Items`, les seules places occupées) ; illisible, il compte comme libre.
fn feu_de_camp_plein(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    host.block_entity(level, pos)
        .and_then(|be| be.data(host))
        .is_some_and(|d| places_prises(&d) >= PLACES_DU_FEU)
}

/// Le nombre d'objets que gardent les données d'un conteneur (`Items`).
fn places_prises(donnees: &Compound) -> usize {
    match donnees.get(&"Items".into()) {
        Some(Tag::List(l)) => l.len(),
        _ => 0,
    }
}

/// Clic droit sur un bloc côté serveur. Vrai si le clic s'arrête là (refus) ; une eau à faire
/// bouillir est posée sur le feu par le jeu lui-même.
pub fn clic_bloc(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    let Some(level) = player.level(host) else {
        return false;
    };
    match sur_le_feu(host, level, pos, stack) {
        Feu::Rien => false,
        Feu::Pose(cle) => {
            // Une bouteille vierge (coffre, chaudron) n'a pas encore son étiquette, posée une fois
            // par seconde : sans elle le feu la refuserait et le joueur la boirait crue (P2-m1).
            etiqueter_en_main(host, player);
            // Un feu de camp plein (quatre objets) ne prend rien : le jeu arrête quand même le clic,
            // mais l'eau ne chauffe pas ; le joueur apprend pourquoi (P3-m2).
            let cle = if feu_de_camp_plein(host, level, pos) { "feu_plein" } else { cle };
            dire(host, player, cle, vec![]);
            false
        }
        Feu::Refus(cle) => {
            dire(host, player, cle, vec![]);
            true
        }
    }
}

/// Une recette d'ébullition au feu de camp : l'objet `objet` dont les composants sont
/// `composants` (JSON) devient `resultat` (JSON) en `EBULLITION_TICKS`. Le seul gabarit des
/// recettes du feu, bouteilles et gourdes (revue F14).
pub(crate) fn recette_du_feu(objet: &str, composants: &str, resultat: &str) -> String {
    format!(
        r#"{{"type":"minecraft:campfire_cooking","ingredient":{{"neoforge:ingredient_type":"neoforge:components","items":{},"components":{}}},"result":{},"cookingtime":{},"experience":0}}"#,
        json(objet),
        composants,
        resultat,
        EBULLITION_TICKS
    )
}

/// Échappe un texte pour une chaîne JSON.
pub(crate) fn json(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len() + 2);
    s.push('"');
    for c in texte.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// Les recettes d'ébullition du mod : une bouteille d'eau d'une provenance à faire bouillir, posée
/// sur un feu de camp allumé, en ressort bouillie après `EBULLITION_TICKS`. Chaque recette
/// reconnaît la provenance notée sur la bouteille ; l'eau de mer et l'eau bouillie n'en ont pas.
///
/// Pas de recette de four : le jeu relit les recettes de four pour son butin (`furnace_smelt`) et
/// ne sait pas lire l'ingrédient par composants ; une seule de ces recettes coupait tout le butin
/// du serveur (« server loot tables unavailable », essai du 14/12/2026). Un ingrédient simple
/// (toute potion) ferait de n'importe quelle potion de l'eau pure : écarté.
pub fn recettes_du_feu() -> Vec<(String, Vec<u8>)> {
    let lore: Vec<String> = cles_lore(Provenance::Pure)
        .into_iter()
        .map(|(cle, rouge)| {
            format!(
                r#"{{"translate":{},"color":"{}","italic":false}}"#,
                json(&cle),
                if rouge { "red" } else { "gray" }
            )
        })
        .collect();
    let resultat = format!(
        r#"{{"id":"minecraft:potion","count":1,"components":{{"minecraft:potion_contents":{{"potion":"minecraft:water"}},"minecraft:custom_data":{{{}:{}}},"minecraft:lore":[{}]}}}}"#,
        json(CLE),
        json(Provenance::Pure.code()),
        lore.join(",")
    );
    let mut recettes: Vec<(String, Vec<u8>)> = Provenance::TOUTES
        .into_iter()
        .filter(|p| p.se_fait_bouillir())
        .map(|p| {
            let recette = recette_du_feu(
                "minecraft:potion",
                &format!(
                    r#"{{"minecraft:potion_contents":{{"potion":"minecraft:water"}},"minecraft:custom_data":{{{}:{}}}}}"#,
                    json(CLE),
                    json(p.code())
                ),
                &resultat,
            );
            (format!("recipe/realistic_survival:eau_bouillie_{}", p.code()), recette.into_bytes())
        })
        .collect();
    recettes.extend(crate::jeu::gourde::recettes_du_feu());
    recettes
}

/// Oublie un joueur parti.
/// Le serveur s'arrête : plus de remplissage en attente (G-F3).
pub fn oublier_le_monde() {
    attentes().clear();
    derniers_clics().clear();
}

pub fn oublier(uuid: u128) {
    attentes().remove(&uuid);
    derniers_clics().remove(&uuid);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_feu_fait_bouillir_toute_eau_sauf_la_mer_et_la_bouillie() {
        let r: Vec<_> = recettes_du_feu().into_iter().filter(|(n, _)| n.contains("eau_bouillie_")).collect();
        let noms: Vec<&str> = r.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(r.len(), 5);
        assert!(
            !noms
                .iter()
                .any(|n| n.contains("_mer") || n.contains("_pure"))
        );
        for (nom, octets) in &r {
            let t = std::str::from_utf8(octets).unwrap();
            // Jamais de four : il coupe le butin du serveur.
            assert!(!t.contains("smelting"), "{nom}");
            assert!(t.contains("\"type\":\"minecraft:campfire_cooking\""));
            assert!(t.contains("\"cookingtime\":1200"));
            assert!(t.contains("\"realistic_survival:eau\":\"pure\""));
            assert!(t.contains("\"translate\":\"eau.realistic_survival.pure\""), "{nom}");
            assert!(!t.contains("\"text\":\"Eau "), "{nom}");
            // Accolades et crochets équilibrés : le texte se lit comme du JSON.
            assert_eq!(t.matches('{').count(), t.matches('}').count());
            assert_eq!(t.matches('[').count(), t.matches(']').count());
        }
        assert_eq!(json("a\"b\\c"), r#""a\"b\\c""#);
    }

    #[test]
    fn un_feu_de_camp_se_dit_plein_a_quatre_objets() {
        let mut d = Compound::new();
        assert_eq!(places_prises(&d), 0);
        d.insert("Items".into(), Tag::List(vec![Tag::Compound(Compound::new()); 3]));
        assert!(places_prises(&d) < PLACES_DU_FEU);
        d.insert("Items".into(), Tag::List(vec![Tag::Compound(Compound::new()); 4]));
        assert_eq!(places_prises(&d), PLACES_DU_FEU);
        d.insert("Items".into(), Tag::Int(4));
        assert_eq!(places_prises(&d), 0, "une donnée d'une autre forme ne compte pas");
    }

    fn langue(texte: &str) -> mod_api::serde_json::Value {
        mod_api::serde_json::from_str(texte).unwrap()
    }

    /// Une clé de message : des mots en minuscules liés par des soulignés.
    fn est_cle(t: &str) -> bool {
        t.contains('_')
            && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && t.starts_with(|c: char| c.is_ascii_lowercase())
    }

    #[test]
    fn chaque_message_du_lot_b_a_son_texte_en_francais_et_en_anglais() {
        let fr = langue(include_str!("../../assets/realistic_survival/lang/fr_fr.json"));
        let en = langue(include_str!("../../assets/realistic_survival/lang/en_us.json"));
        let mut vues = 0;
        for source in [
            include_str!("../domaine/eau.rs"),
            include_str!("gourde.rs"),
            include_str!("bouilloire.rs"),
            include_str!("eau.rs"),
        ] {
            let code = source.split("#[cfg(test)]").next().unwrap();
            for (i, t) in code.split('"').enumerate() {
                if i % 2 == 0 || !est_cle(t) {
                    continue;
                }
                let message = format!("message.realistic_survival.{t}");
                let infobulle = format!("infobulle.realistic_survival.{t}");
                let cle = if fr.get(&message).is_some() { message } else { infobulle };
                assert!(fr[&cle].is_string() && en[&cle].is_string(), "{t} sans texte");
                vues += 1;
            }
        }
        assert!(vues > 50, "{vues}");
        // le nom traduit d'une eau est celui que le mod écrit sur la bouteille
        for p in Provenance::TOUTES {
            let cle = format!("eau.realistic_survival.{}", p.code());
            assert_eq!(fr[&cle], p.libelle(), "{cle}");
            assert!(en[&cle].is_string());
        }
        assert!(fr["eau.realistic_survival.comment_bouillir"].is_string());
        assert!(en["eau.realistic_survival.comment_bouillir"].is_string());
    }

    #[test]
    fn les_anciennes_bouteilles_migrent_vers_translate_et_gardent_le_lore_tiers() {
        // Une ancienne bouteille (lore littéral FR) est détectée par `lore_contient_ancien`.
        let mut ancien = anciennes_lignes_de(Provenance::Lac);
        let tiers = ligne_ancienne("Souvenir de voyage", false);
        ancien.push(tiers.clone());
        assert!(lore_contient_ancien(&ancien));

        // Migration : les lignes françaises disparaissent, remplacées par `translate`, et le lore tiers reste.
        let migre = construire_lore(Provenance::Lac, Some(&ancien));
        assert!(!lore_contient_ancien(&migre));
        assert_eq!(migre.len(), 3);
        assert_eq!(migre[0], ligne_traduite("eau.realistic_survival.lac", Provenance::Lac.dangereuse()));
        assert_eq!(migre[1], ligne_traduite("eau.realistic_survival.comment_bouillir", false));
        assert_eq!(migre[2], tiers);
        assert_eq!(
            construire_lore(Provenance::Marais, None)[0],
            ligne_traduite("eau.realistic_survival.marais", true)
        );

        // Idempotence : repasser une bouteille déjà migrée donne le même lore exact.
        assert_eq!(construire_lore(Provenance::Lac, Some(&migre)), migre);

        // Troncature de sûreté sur un lore tiers hostile de 256 lignes (borne `LIGNES_MAX`).
        let hostile: Vec<Tag> = (0..256).map(|i| ligne_ancienne(&format!("Ligne {i}"), false)).collect();
        let borne = construire_lore(Provenance::Pure, Some(&hostile));
        assert_eq!(borne.len(), 1 + LIGNES_MAX);

        // Cache dédoublonné : pas de copies redondantes de `COMMENT_BOUILLIR`.
        assert_eq!(ANCIENS_LORES.len(), Provenance::TOUTES.len() + 1 + ANCIENNES_LIGNES.len());
    }
}
