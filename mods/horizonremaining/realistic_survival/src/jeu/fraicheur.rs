//! La fraîcheur des vivres en jeu (§10 C, lot E du 15/12/2026, revu après les trois revues). Les
//! règles sont dans `domaine::conservation` ; ici, la marque posée sur l'objet et les moments où on
//! la relit.
//!
//! Un aliment porte dans `minecraft:custom_data` son âge effectif (jours à vitesse 1), la date où il
//! a été vu (`vu`, tics du calendrier : une nuit dormie compte, A6), la température d'alors (`t`) et
//! ses heures passées sous 0 °C dans un conteneur (`gel`, A5 ; 6 heures ou plus : congelé), et
//! ses heures de dégel (`degel`, règles du 17/12/2026). Quand on le revoit, le temps passé
//! compte à la plus basse des deux températures, celle d'alors et celle de maintenant (E16) :
//! - dans l'inventaire du joueur, une fois par minute, à la température du joueur ; les deux mains
//!   ne sont pas réécrites (l'objet tenu ne doit pas sauter à chaque minute), mais un aliment sans
//!   marque y est marqué une fois (F6) ;
//! - dans un coffre, un tonneau du jeu, un four… à son ouverture et à sa fermeture, à la
//!   température du lieu ;
//! - à la bouchée, pour savoir s'il est avarié ;
//! - au ramassage, un aliment sans marque est marqué frais (F6).
//!
//! À la connexion, la date de chaque aliment du joueur repart de maintenant : un inventaire hors
//! ligne ne vieillit pas (S5). Module coupé, les dates avancent sans que rien vieillisse (F8).
//!
//! Un aliment congelé porte le reflet d'un objet enchanté (`minecraft:enchantment_glint_override`)
//! et une ligne « Congelé » dans son infobulle ; il ne se mange pas (`refuse_de_manger`). Quand on
//! ouvre un conteneur, son titre dit sa température (`montrer_temperature`, `titre_du_conteneur`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api::{
    Compound, Host, HostTransaction, ItemEntityRef, ItemPlace, ItemResource, ItemStack, LevelRef, PlayerRef, ServerHost,
    Tag, Text,
};

use crate::domaine::conservation::{
    self, ECART_REECRITURE, Lieu, Vieilli, comestible, gele, harmoniser, heures_lues, jours_affiches, jours_restants,
    temperature_du_passage, vieillir,
};
use crate::jeu::eau::{composant, donnees_changees};
use crate::jeu::etat::{self, EtatJoueur, JOUEUR};
use crate::jeu::serveur::{self, journal_une_fois, lire};

/// Clé de la marque dans les données de l'objet.
const CLE: &str = "realistic_survival:frais";
/// Les emplacements du sac et de la barre.
const SAC: std::ops::Range<i32> = 0..36;
/// La main gauche.
const MAIN_GAUCHE: i32 = -106;
/// Une passe par minute dans l'inventaire de chaque joueur.
pub const PERIODE: i64 = 1200;
/// Emplacements d'un conteneur regardés à chaque passe (un mod peut en offrir des milliers) : la
/// fenêtre tourne d'une passe à l'autre (S8).
const EMPLACEMENTS_MAX: usize = 256;
/// Un conteneur revu moins de 30 s après sa dernière passe n'est pas revieilli (S11).
const REVU_APRES: i64 = 600;
const CONTENEURS_RETENUS: usize = 4096;

static PASSES: AtomicUsize = AtomicUsize::new(0);
/// Le tic de la dernière passe de chaque conteneur, par niveau et position.
type Vus = HashMap<(LevelRef, [i32; 3]), i64>;
static VUS: LazyLock<Mutex<Vus>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Le module conservation est-il allumé ?
pub fn module_actif() -> bool {
    etat::reglages().modules.conservation
}

/// La marque d'un aliment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marque {
    pub age: f32,
    pub vu: i64,
    /// La température notée au dernier passage.
    pub t: Option<f32>,
    /// Heures cumulées sous 0 °C dans un conteneur.
    pub gel: f32,
    /// Heures de dégel d'un aliment congelé (absentes des marques d'avant le 17/12/2026 : 0).
    pub degel: f32,
}

impl Marque {
    /// Une marque neuve : frais, vu `maintenant`, sans température notée.
    pub fn fraiche(maintenant: i64) -> Marque {
        Marque { age: 0.0, vu: maintenant, t: None, gel: 0.0, degel: 0.0 }
    }

    /// L'état de l'aliment que dit la marque.
    fn etat(&self) -> Vieilli {
        Vieilli { age: self.age, gel: self.gel, degel: self.degel }
    }

    /// La marque d'après un passage, vu `maintenant` à `t` °C.
    fn apres(v: Vieilli, maintenant: i64, t: Option<f32>) -> Marque {
        Marque { age: v.age, vu: maintenant, t, gel: v.gel, degel: v.degel }
    }
}

fn nombre(m: &Compound, cle: &str) -> Option<f32> {
    match m.get(&cle.into()) {
        Some(Tag::Float(b)) => Some(f32::from_bits(*b)),
        Some(Tag::Double(b)) => Some(f64::from_bits(*b) as f32),
        // Une marque écrite à la main (`/give`) peut porter des entiers.
        Some(Tag::Int(v)) => Some(*v as f32),
        Some(Tag::Long(v)) => Some(*v as f32),
        Some(Tag::Short(v)) => Some(*v as f32),
        Some(Tag::Byte(v)) => Some(*v as f32),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

/// La marque lue sur l'objet, s'il en porte une.
pub fn lu(stack: &ItemStack) -> Option<Marque> {
    let Some(Tag::Compound(d)) = composant(stack, "minecraft:custom_data") else { return None };
    let Some(Tag::Compound(m)) = d.get(&CLE.into()) else { return None };
    marque_lue(m)
}

/// La version des marques depuis les règles du froid (17/12/2026). Avant, `gel` ne retombait jamais :
/// un aliment passé 6 heures dans un coffre froid gardait `gel` à 6 ou plus une fois revenu au
/// chaud, et se mangeait.
const VERSION: i32 = 2;

/// La marque lue dans ses données ; `None` sans date. Les heures absentes (marque d'avant le dégel),
/// illisibles ou démesurées sont ramenées à une valeur sûre. Une marque d'avant la version 2 dont
/// `gel` dit « gelé » ne l'est restée que si sa température notée est sous 0 °C : sinon l'aliment
/// était revenu au chaud, il n'est pas congelé (rien ne se perd au chargement d'un vieux monde).
fn marque_lue(m: &Compound) -> Option<Marque> {
    let vu = match m.get(&"vu".into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => *v as i64,
        _ => return None,
    };
    let t = nombre(m, "t");
    let mut gel = heures_lues(nombre(m, "gel").unwrap_or(0.0));
    let version = match m.get(&"v".into()) {
        Some(Tag::Int(v)) => *v,
        _ => 1,
    };
    if version < VERSION && gele(gel) && !t.is_some_and(conservation::froid) {
        gel = 0.0;
    }
    Some(Marque {
        age: conservation::age_lu(nombre(m, "age").unwrap_or(0.0)),
        vu,
        t,
        gel,
        degel: conservation::degel_lu(nombre(m, "degel").unwrap_or(0.0)),
    })
}

/// Les données d'une marque, telles qu'on les écrit sur l'objet.
fn donnees_de(m: &Marque) -> Compound {
    let mut c = Compound::new();
    c.insert("v".into(), Tag::Int(VERSION));
    c.insert("age".into(), Tag::Float(conservation::age_lu(m.age).to_bits()));
    c.insert("vu".into(), Tag::Long(m.vu));
    if let Some(t) = m.t.filter(|t| t.is_finite()) {
        c.insert("t".into(), Tag::Float(t.to_bits()));
    }
    let gel = heures_lues(m.gel);
    if gel > 0.0 {
        c.insert("gel".into(), Tag::Float(gel.to_bits()));
    }
    let degel = conservation::degel_lu(m.degel);
    if degel > 0.0 {
        c.insert("degel".into(), Tag::Float(degel.to_bits()));
    }
    c
}

/// Le composant du jeu qui donne (ou retire) le reflet d'un objet enchanté.
const REFLET: &str = "minecraft:enchantment_glint_override";

/// L'objet porte-t-il le reflet que le mod lui donne quand il est congelé ?
fn a_le_reflet(stack: &ItemStack) -> bool {
    matches!(composant(stack, REFLET), Some(Tag::Byte(b)) if *b != 0)
}

/// Les composants d'un objet avec ou sans le reflet, les autres gardés. Sans reflet, le composant
/// est ôté (et non mis à faux), pour qu'un aliment décongelé s'empile avec un frais. `None` : rien
/// à changer.
fn patch_avec_reflet(patch: &Compound, reflet: bool) -> Option<Compound> {
    let actuel = patch.get(&REFLET.into());
    let retrait = format!("!{REFLET}");
    let deja = if reflet {
        matches!(actuel, Some(Tag::Byte(1))) && !patch.contains_key(&retrait.as_str().into())
    } else {
        actuel.is_none()
    };
    if deja {
        return None;
    }
    let mut p = patch.clone();
    if reflet {
        // Un retrait du reflet laissé par une commande ou un autre mod l'emporterait.
        p.remove(&retrait.as_str().into());
        p.insert(REFLET.into(), Tag::Byte(1));
    } else {
        p.remove(&REFLET.into());
    }
    Some(p)
}

/// L'objet portant cette marque, et le reflet d'un objet enchanté s'il est congelé (module allumé ;
/// coupé, le reflet part : rien ne dirait pourquoi l'aliment brille).
fn marque(stack: &ItemStack, m: &Marque) -> Option<ItemStack> {
    let mut s = donnees_changees(stack, |d| {
        d.insert(CLE.into(), Tag::Compound(donnees_de(m)));
    })?;
    let patch = s.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if let Some(p) = patch_avec_reflet(&patch, gele(m.gel) && module_actif()) {
        s.set_components(p).ok()?;
    }
    Some(s)
}

/// La température que voit le joueur : la pièce où il est, sinon dehors (`None` : inconnue). La
/// seule lecture de cette température pour la fraîcheur (F14).
pub fn temperature_de(e: &EtatJoueur) -> Option<f32> {
    let t = if e.t_interieur.is_finite() { e.t_interieur } else { e.t_amb };
    t.is_finite().then_some(t)
}

pub fn temperature_du_joueur(host: &mut dyn ServerHost, uuid: u128) -> Option<f32> {
    lire(host, &JOUEUR, mod_api::Holder::Player(uuid)).and_then(|e| temperature_de(&e))
}

/// Ce que devient l'aliment `maintenant`, vu en `lieu` (sa température, conteneur ou non, feu
/// proche). `None` pour un objet qui ne s'abîme pas. Sans marque, il est frais.
fn passe(host: &dyn Host, stack: &ItemStack, maintenant: i64, lieu: Lieu) -> Option<Vieilli> {
    let id = stack.item().id(host);
    let m = lu(stack).unwrap_or(Marque::fraiche(maintenant));
    let lieu = Lieu { t: temperature_du_passage(m.t, lieu.t), ..lieu };
    vieillir(&id, m.etat(), maintenant.saturating_sub(m.vu), lieu)
}

/// L'âge de l'aliment tenu, maintenant, à la température `t` du joueur ; 0 sans calendrier.
pub fn age_actuel(host: &dyn Host, stack: &ItemStack, t: f32) -> f32 {
    etat::calendrier().and_then(|c| passe(host, stack, c, Lieu::inventaire(t))).map_or(0.0, |v| v.age)
}

/// L'aliment est-il avarié maintenant ? Faux si le module est coupé.
pub fn avarie(host: &dyn Host, stack: &ItemStack, t: f32) -> bool {
    module_actif() && conservation::avarie(&stack.item().id(host), age_actuel(host, stack, t))
}

/// L'objet rendu par un bloc de réserve, marqué de cet âge (A8 : l'âge du plus vieux morceau).
/// Sans module, sans calendrier ou pour un objet qui ne s'abîme pas : l'objet tel quel.
pub fn avec_age(host: &dyn Host, stack: ItemStack, age: f32) -> ItemStack {
    let Some(maintenant) = etat::calendrier() else { return stack };
    if !module_actif() || conservation::duree(&stack.item().id(host)).is_none() {
        return stack;
    }
    marque(&stack, &Marque { age, ..Marque::fraiche(maintenant) }).unwrap_or(stack)
}

/// L'aliment est-il congelé, d'après sa marque et son reflet, que seul le serveur pose (et ôte
/// module coupé) ? Il ne se mange pas avant d'avoir dégelé (règles du 17/12/2026). Ne lit que
/// l'objet, pas les réglages, qu'un serveur dédié et son client lisent chacun chez soi : le client
/// et le serveur répondent pareil.
pub fn congele(stack: &ItemStack) -> bool {
    a_le_reflet(stack) && lu(stack).is_some_and(|m| gele(m.gel))
}

/// `living_entity_use_item_start` : un aliment congelé ne se mange pas. Le serveur le dit au
/// joueur ; le client refuse de même, pour ne pas montrer une bouchée que le serveur refuse.
pub fn refuse_de_manger(host: mod_api::HostSide, entite: Option<i32>, stack: &ItemStack) -> bool {
    if entite.is_some() || !congele(stack) {
        return false;
    }
    if let mod_api::HostSide::Server(h) = host
        && let Some(j) = h.players().acting_player()
    {
        crate::jeu::eau::dire(h, j, "aliment_congele", vec![]);
    }
    true
}

/// Les aliments de ces emplacements vieillis jusqu'à `maintenant` à `t` °C, leurs âges rapprochés
/// par sorte, puis réécrits (seulement si leur âge a bougé d'au moins 0,01 jour, S11). Module coupé
/// (`actif` faux) : seule leur date avance (F8). Rend les emplacements réécrits.
fn mettre_a_jour(host: &mut dyn ServerHost, places: &[ItemPlace], maintenant: i64, lieu: Lieu, actif: bool) -> Vec<usize> {
    // (indice, identifiant, objet, marque d'avant, âge et gel d'après)
    type Vivre = (usize, String, ItemStack, Option<Marque>, Vieilli);
    let mut vivres: Vec<Vivre> = Vec::new();
    for (i, place) in places.iter().enumerate() {
        let Some(s) = place.stack(host) else { continue };
        let id = s.item().id(host).to_string();
        if let Some(v) = passe(host, &s, maintenant, lieu) {
            let avant = lu(&s);
            vivres.push((i, id, s, avant, v));
        }
    }
    // Les âges se rapprochent par sorte, les congelés à part : un aliment congelé garde son âge.
    let mut sortes: Vec<(&str, bool)> = vivres.iter().map(|v| (v.1.as_str(), v.4.congele())).collect();
    sortes.sort_unstable();
    sortes.dedup();
    let mut nouveaux: Vec<(usize, ItemStack)> = Vec::new();
    for (id, congele) in sortes {
        let de_l_id: Vec<&Vivre> = vivres.iter().filter(|v| v.1 == id && v.4.congele() == congele).collect();
        let ages: Vec<f32> = de_l_id.iter().map(|v| v.4.age).collect();
        let ages = if congele { ages } else { harmoniser(&ages) };
        // Deux piles congelées d'une même sorte avec le même âge (et sans dégel) entrées à des
        // instants différents gardent des `(vu, t)` distincts sinon `is_stackable_with` les refuse
        // (contre-revue FROID-M2) : on aligne leurs `(vu, t)` quand plusieurs piles divergent.
        let aligner_congeles = actif
            && congele
            && congeles_a_aligner(&de_l_id.iter().map(|v| (v.3, v.4)).collect::<Vec<_>>());
        for (v, a) in de_l_id.iter().zip(ages) {
            let nouvelle = match (actif, v.3) {
                // Module coupé : la date avance, et le reflet résiduel part même si `m.vu == maintenant` (FROID-m3).
                (false, Some(m)) if m.vu != maintenant || a_le_reflet(&v.2) => Marque { vu: maintenant, ..m },
                (false, _) => continue,
                (true, Some(m))
                    if !aligner_congeles
                        && !a_reecrire(id, &m, &Vieilli { age: a, ..v.4 }, lieu.t, a_le_reflet(&v.2), true) =>
                {
                    continue;
                }
                (true, _) => Marque::apres(Vieilli { age: a, ..v.4 }, maintenant, Some(lieu.t)),
            };
            if let Some(n) = marque(&v.2, &nouvelle) {
                nouveaux.push((v.0, n));
            }
        }
    }
    let mut ecrits = Vec::new();
    for (i, n) in nouveaux {
        if crate::jeu::eau::remplacer(host, &places[i], n) {
            ecrits.push(i);
        }
    }
    ecrits
}

/// Vrai si au moins deux piles congelées de même sorte et même âge (sans dégel) portent des
/// marques `(vu, t, gel)` différentes qui empêcheraient `reunir_les_piles` de les fusionner (FROID-M2).
fn congeles_a_aligner(piles: &[(Option<Marque>, Vieilli)]) -> bool {
    if piles.len() < 2 {
        return false;
    }
    for i in 0..piles.len() {
        let Some(mi) = piles[i].0 else { continue };
        if piles[i].1.degel != 0.0 {
            continue;
        }
        for j in (i + 1)..piles.len() {
            let Some(mj) = piles[j].0 else { continue };
            if piles[j].1.degel != 0.0 {
                continue;
            }
            if (piles[i].1.age - piles[j].1.age).abs() < 1e-6
                && (mi.vu != mj.vu
                    || mi.t.map(f32::to_bits) != mj.t.map(f32::to_bits)
                    || mi.gel.to_bits() != mj.gel.to_bits())
            {
                return true;
            }
        }
    }
    false
}

/// La marque d'un aliment est-elle à réécrire ? Quand son âge a bougé d'au moins 0,01 jour (S11),
/// qu'il s'est congelé ou décongelé, ou que la température notée ne le fait plus vieillir de la même
/// façon que celle d'ici (P5-E-M1) : sans cela, un aliment sorti d'une glacière et rangé au désert
/// dans la minute garderait sa température de glacière ; et un aliment congelé sorti au chaud
/// garderait sa température de congélateur, sans jamais dégeler. Aussi quand son reflet ne dit plus
/// s'il est congelé (une marque d'avant le reflet). Avec `suivre_le_degel`, aussi à chaque pas du
/// dégel : sans cela, le dégel ne serait compté qu'à partir de la date notée, perdu à la reconnexion,
/// et le feu du moment vaudrait pour tout l'intervalle. Les mains ne le suivent pas (l'objet tenu
/// ne doit pas sauter à chaque minute) : leur dégel est noté au départ du joueur.
fn a_reecrire(id: &str, m: &Marque, apres: &Vieilli, t: f32, reflet: bool, suivre_le_degel: bool) -> bool {
    (apres.age - m.age).abs() >= ECART_REECRITURE
        || gele(m.gel) != apres.congele()
        || (apres.gel - m.gel).abs() >= 0.05
        || reflet != (apres.congele() && module_actif())
        || (suivre_le_degel && apres.degel != m.degel)
        || !meme_regime(id, apres.congele(), m.t, t)
}

/// La température notée `avant` et celle d'ici `t` font-elles vieillir cet aliment de la même façon
/// (`conservation::meme_regime`) ? Une marque sans température n'en a pas encore : non.
fn meme_regime(id: &str, congele: bool, avant: Option<f32>, t: f32) -> bool {
    let Some((famille, _)) = conservation::duree(id) else { return true };
    avant.is_some_and(|a| conservation::meme_regime(famille, congele, a, t))
}

/// Réunit les piles identiques parmi ces emplacements, la seconde dans la première.
fn reunir_les_piles(host: &mut dyn ServerHost, places: &[ItemPlace], parmi: &[usize]) {
    for (k, &i) in parmi.iter().enumerate() {
        for &j in &parmi[k + 1..] {
            let (Some(a), Some(b)) = (places[i].stack(host), places[j].stack(host)) else { continue };
            if !a.is_stackable_with(&b) {
                continue;
            }
            let max = host.max_stack_size(a.item()).unwrap_or(64);
            let n = max.saturating_sub(a.count()).min(b.count());
            if n == 0 {
                continue;
            }
            let r = ItemResource::of(&b);
            let _ = host.transaction(|h, tx| {
                if places[j].extract(h, tx, &r, n) != n || places[i].insert(h, tx, &r, n) != n {
                    return Err(());
                }
                Ok(())
            });
        }
    }
}

/// Les emplacements de la même sorte que ceux qui ont été réécrits (F12 : on ne réunit que les
/// piles des aliments réécrits).
fn de_meme_sorte(host: &mut dyn ServerHost, places: &[ItemPlace], ecrits: &[usize]) -> Vec<usize> {
    let mut id = |i: usize| places[i].stack(host).map(|s| s.item().id(host).to_string());
    let sortes: Vec<String> = ecrits.iter().filter_map(|&i| id(i)).collect();
    (0..places.len()).filter(|&i| id(i).is_some_and(|s| sortes.contains(&s))).collect()
}

/// Les mains, que la passe de chaque minute ne réécrit pas (l'objet tenu ne doit pas sauter) : un
/// aliment sans marque y est marqué frais (F6) ; un aliment congelé y est réécrit quand il passe
/// 0 °C (sorti du froid, il note la température d'ici pour dégeler) et quand il a dégelé, pour qu'il
/// se mange et perde son reflet. Module coupé (`actif` faux), seul le reflet y est ôté.
fn passer_les_mains(host: &mut dyn ServerHost, player: PlayerRef, maintenant: i64, lieu: Lieu, actif: bool) {
    let uuid = player.uuid();
    let tenu = player.selected_slot(host).map(|s| s as i32);
    for slot in tenu.into_iter().chain([MAIN_GAUCHE]) {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(s) = place.stack(host) else { continue };
        let id = s.item().id(host);
        if conservation::duree(&id).is_none() {
            continue;
        }
        let nouvelle = match lu(&s) {
            Some(m) if !actif && a_le_reflet(&s) => m,
            _ if !actif => continue,
            None => Marque::fraiche(maintenant),
            Some(m) if gele(m.gel) || a_le_reflet(&s) => {
                let Some(v) = passe(host, &s, maintenant, lieu) else { continue };
                if !a_reecrire(&id, &m, &v, lieu.t, a_le_reflet(&s), false) {
                    continue;
                }
                Marque::apres(v, maintenant, Some(lieu.t))
            }
            Some(_) => continue,
        };
        if let Some(n) = marque(&s, &nouvelle) {
            crate::jeu::eau::remplacer(host, &place, n);
        }
    }
}

/// Le lieu du joueur pour ses vivres : sa température, hors conteneur, et un feu à moins de 3 blocs
/// (que la chaleur du corps a déjà cherché) qui décongèle deux fois plus vite.
fn lieu_du_joueur(uuid: u128, t: f32) -> Lieu {
    Lieu { feu: etat::memoire(uuid).feu_proche, ..Lieu::inventaire(t) }
}

/// Une fois par minute pour chaque joueur : son sac et sa barre, sans les mains.
pub fn inventaire(host: &mut dyn ServerHost, player: PlayerRef) {
    if player.is_spectator(host).unwrap_or(false) {
        return;
    }
    let Some(maintenant) = etat::calendrier() else { return };
    let actif = module_actif();
    let uuid = player.uuid();
    let Some(t) = temperature_du_joueur(host, uuid) else { return };
    let tenu = player.selected_slot(host).map(|s| s as i32);
    let places: Vec<ItemPlace> = SAC
        .filter(|s| Some(*s) != tenu)
        .map(|slot| ItemPlace::PlayerSlot { player: uuid, slot })
        .collect();
    let lieu = lieu_du_joueur(uuid, t);
    let ecrits = mettre_a_jour(host, &places, maintenant, lieu, actif);
    passer_les_mains(host, player, maintenant, lieu, actif);
    if !ecrits.is_empty() {
        let parmi = de_meme_sorte(host, &places, &ecrits);
        reunir_les_piles(host, &places, &parmi);
    }
}

/// Le joueur se connecte : ses aliments repartent de maintenant, sans vieillir du temps passé hors
/// ligne (E16, S5). Les deux mains ne sont pas revues chaque minute : un aliment tenu y vieillit
/// d'abord jusqu'au départ du joueur (P5-E-M1), que dit la dernière passe de son sac (la marque la
/// plus récente du sac, et sa température).
pub fn connexion(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(maintenant) = etat::calendrier() else { return };
    let actif = module_actif();
    let uuid = player.uuid();
    let tenu = player.selected_slot(host).map(|s| s as i32);
    let mut lus: Vec<(ItemPlace, ItemStack, Marque, bool)> = Vec::new();
    for slot in SAC.chain([MAIN_GAUCHE]) {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(s) = place.stack(host) else { continue };
        if let Some(m) = lu(&s) {
            let en_main = slot == MAIN_GAUCHE || Some(slot) == tenu;
            lus.push((place, s, m, en_main));
        }
    }
    let depart = depart_du_sac(lus.iter().filter(|l| !l.3).map(|l| l.2));
    for (place, s, m, en_main) in lus {
        let rattrape = if en_main && actif { rattraper(&s.item().id(host), m, depart) } else { m };
        let nouvelle = Marque { vu: maintenant, ..rattrape };
        if nouvelle != m
            && let Some(n) = marque(&s, &nouvelle)
        {
            crate::jeu::eau::remplacer(host, &place, n);
        }
    }
}

/// Le joueur s'en va : les aliments de ses deux mains, que la passe de chaque minute ne réécrit
/// pas, vieillissent jusqu'à maintenant, à la température du joueur (revue de la passe 5, P5-E-M1).
/// À appeler avant que l'état du joueur soit oublié. Sans cet appel (arrêt brutal), `connexion`
/// prend la dernière passe du sac pour départ.
pub fn deconnexion(host: &mut dyn ServerHost, joueur: u128) {
    if !module_actif() {
        return;
    }
    let Some(player) = host.player(joueur) else { return };
    if player.is_spectator(host).unwrap_or(false) {
        return;
    }
    let Some(maintenant) = etat::calendrier() else { return };
    let Some(t) = temperature_du_joueur(host, joueur) else { return };
    let tenu = player.selected_slot(host).map(|s| s as i32);
    for slot in tenu.into_iter().chain([MAIN_GAUCHE]) {
        let place = ItemPlace::PlayerSlot { player: joueur, slot };
        let Some(s) = place.stack(host) else { continue };
        let Some(m) = lu(&s) else { continue };
        let Some(v) = passe(host, &s, maintenant, lieu_du_joueur(joueur, t)) else { continue };
        let nouvelle = Marque::apres(v, maintenant, Some(t));
        if nouvelle != m
            && let Some(n) = marque(&s, &nouvelle)
        {
            crate::jeu::eau::remplacer(host, &place, n);
        }
    }
}

/// Le départ du joueur, lu dans son sac : la date et la température de la marque la plus récente.
fn depart_du_sac(marques: impl Iterator<Item = Marque>) -> Option<(i64, Option<f32>)> {
    marques.max_by_key(|m| m.vu).map(|m| (m.vu, m.t))
}

/// La marque d'un aliment tenu, vieillie de sa date jusqu'au départ du joueur, à la plus basse de la
/// température qu'il porte et de celle du départ. Sans départ connu, ou déjà à jour, telle quelle.
fn rattraper(id: &str, m: Marque, depart: Option<(i64, Option<f32>)>) -> Marque {
    let Some((fin, t_depart)) = depart.filter(|(fin, _)| *fin > m.vu) else { return m };
    let t = temperature_du_passage(m.t, t_depart.unwrap_or(f32::NAN));
    match vieillir(id, m.etat(), fin.saturating_sub(m.vu), Lieu::inventaire(t)) {
        Some(v) => Marque::apres(v, fin, t.is_finite().then_some(t)),
        None => m,
    }
}

/// Un aliment ramassé sans marque est marqué frais (F6) : sans cela, tenu en main, il ne
/// vieillirait jamais.
pub fn ramasse(host: &mut dyn ServerHost, item: ItemEntityRef) {
    if !module_actif() {
        return;
    }
    let Some(maintenant) = etat::calendrier() else { return };
    let Some(s) = item.stack(host) else { return };
    if lu(&s).is_some() || conservation::duree(&s.item().id(host)).is_none() {
        return;
    }
    if let Some(n) = marque(&s, &Marque::fraiche(maintenant)) {
        let _ = item.set_stack(host, n);
    }
}

/// Un conteneur s'ouvre en `pos` : ses aliments vieillissent du temps passé dedans, à la plus basse
/// de la température notée et de celle du lieu, et la température du lieu est notée (E16). Ses piles
/// d'un même aliment se réunissent (E13).
pub fn conteneur(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    // Un spectateur regarde sans toucher : le conteneur n'est pas réécrit (P5-E-m2).
    if player.is_spectator(host).unwrap_or(false) {
        return;
    }
    let Some(maintenant) = etat::calendrier() else { return };
    let actif = module_actif();
    let Some(level) = player.level(host) else { return };
    {
        let mut vus = etat::verrou(&VUS);
        let jeu = etat::game_time();
        if vus.get(&(level, pos)).is_some_and(|&v| jeu.saturating_sub(v) < REVU_APRES) {
            return;
        }
        if vus.len() >= CONTENEURS_RETENUS {
            vus.clear();
        }
        vus.insert((level, pos), jeu);
    }
    let Some(t) = temperature_du_conteneur(host, player, pos) else { return };
    let Some(taille) = level.capability(host, &mod_api::ITEMS, pos, None).map(|h| h.size(host)) else { return };
    let places = emplacements(level, pos, taille);
    let ecrits = mettre_a_jour(host, &places, maintenant, Lieu::conteneur(t), actif);
    if !ecrits.is_empty() {
        let parmi = de_meme_sorte(host, &places, &ecrits);
        reunir_les_piles(host, &places, &parmi);
    }
}

/// La température du conteneur en `pos`, celle qui fait vieillir ce qu'il garde
/// (`serveur::temperature_de_stockage`) : la seule lecture pour la fraîcheur et pour son titre.
fn temperature_du_conteneur(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> Option<f32> {
    let level = player.level(host)?;
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    serveur::temperature_de_stockage(host, level, &dimension, pos).filter(|t| t.is_finite())
}

/// Le conteneur dont chaque joueur a la température au titre.
static OUVERTS: LazyLock<Mutex<HashMap<u128, [i32; 3]>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Un menu s'ouvre (`pos` : son bloc, s'il en a un) : la température d'un conteneur à objets est
/// envoyée au client du joueur (`etat::CONTENEUR`), qui l'écrit dans le titre
/// (`titre_du_conteneur`) ; un autre menu efface celle d'avant. Module coupé, rien. Pendant
/// l'attente d'arrivée, rien ne s'écrit dans l'état synchronisé (`serveur::ATTENTE_D_ARRIVEE`).
pub fn montrer_temperature(host: &mut dyn ServerHost, player: PlayerRef, pos: Option<[i32; 3]>) {
    let uuid = player.uuid();
    if serveur::en_arrivee(uuid) {
        return;
    }
    let pos = pos.filter(|p| {
        module_actif() && player.level(host).is_some_and(|l| l.capability(host, &mod_api::ITEMS, *p, None).is_some())
    });
    let t = pos.and_then(|p| temperature_du_conteneur(host, player, p));
    match (pos, t) {
        (Some(p), Some(_)) => etat::verrou(&OUVERTS).insert(uuid, p),
        _ => etat::verrou(&OUVERTS).remove(&uuid),
    };
    ecrire_la_temperature(host, uuid, t);
}

/// La température du titre, écrite seulement si elle change, ou s'il y en a une à effacer : un
/// joueur qui n'a jamais ouvert de conteneur ne reçoit rien.
fn ecrire_la_temperature(host: &mut dyn ServerHost, uuid: u128, t: Option<f32>) {
    let holder = mod_api::Holder::Player(uuid);
    if t.is_none() && !matches!(etat::CONTENEUR.get_existing(host.attachments(), holder), Ok(Some(Some(_)))) {
        return;
    }
    serveur::ecrire_si_change(host, &etat::CONTENEUR, holder, t);
}

/// Le conteneur se ferme : la passe se refait (la mémoire des 30 s est oubliée pour lui), ce qui
/// note la température du lieu sur ce qu'on y a laissé ; son titre n'a plus de température (si
/// c'est bien lui qui l'avait : un menu ouvert par-dessus se ferme après l'ouverture du suivant).
pub fn conteneur_ferme(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    if let Some(level) = player.level(host) {
        etat::verrou(&VUS).remove(&(level, pos));
    }
    let uuid = player.uuid();
    let le_sien = {
        let mut ouverts = etat::verrou(&OUVERTS);
        let le_sien = ouverts.get(&uuid) == Some(&pos);
        if le_sien {
            ouverts.remove(&uuid);
        }
        le_sien
    };
    if le_sien && !serveur::en_arrivee(uuid) {
        ecrire_la_temperature(host, uuid, None);
    }
    conteneur(host, player, pos);
}

/// Le joueur s'en va : son conteneur ouvert est oublié.
pub fn oublier(uuid: u128) {
    etat::verrou(&OUVERTS).remove(&uuid);
}

/// Efface une température de conteneur résiduelle (persistée après une déconnexion ou une mort
/// menu ouvert) ou lorsque le module fraîcheur est coupé pendant qu'un conteneur est ouvert
/// (contre-revue FROID-m4 / FROID-M4).
pub fn nettoyer_conteneur(host: &mut dyn ServerHost, uuid: u128) {
    if !module_actif() {
        etat::verrou(&OUVERTS).remove(&uuid);
        ecrire_la_temperature(host, uuid, None);
    } else if !etat::verrou(&OUVERTS).contains_key(&uuid) {
        ecrire_la_temperature(host, uuid, None);
    }
}

/// Les emplacements d'un conteneur, au plus `EMPLACEMENTS_MAX`, la fenêtre tournant d'une passe à
/// l'autre dans un grand conteneur (S8).
fn emplacements(level: LevelRef, pos: [i32; 3], taille: usize) -> Vec<ItemPlace> {
    let debut = if taille > EMPLACEMENTS_MAX {
        journal_une_fois(
            "conteneur trop grand",
            &format!("un conteneur de {taille} emplacements : {EMPLACEMENTS_MAX} vieillissent à chaque passe, à tour de rôle"),
        );
        PASSES.fetch_add(1, Ordering::Relaxed).wrapping_mul(EMPLACEMENTS_MAX) % taille
    } else {
        0
    };
    (0..taille.min(EMPLACEMENTS_MAX))
        .map(|k| ItemPlace::BlockEntity { level, pos, side: None, slot: (debut + k) % taille })
        .collect()
}

/// Le monde se ferme.
pub fn oublier_le_monde() {
    etat::verrou(&VUS).clear();
    etat::verrou(&OUVERTS).clear();
}

/// La clé et les arguments de la ligne d'infobulle d'un aliment marqué. Sans marque, rien : le
/// serveur seul dit la fraîcheur (F15).
fn ligne(id: &str, m: Option<Marque>) -> Option<(&'static str, Vec<String>)> {
    let m = m?;
    let restant = jours_restants(id, m.age)?;
    if restant <= 0.0 {
        return Some((if comestible(id) { "fraicheur_avarie" } else { "fraicheur_compost" }, vec![]));
    }
    if restant < 1.0 {
        return Some(("fraicheur_moins_d_un_jour", vec![]));
    }
    let n = jours_affiches(id, restant)?;
    Some((if n == 1 { "fraicheur_jour" } else { "fraicheur_jours" }, vec![n.to_string()]))
}

/// La ligne d'infobulle d'un aliment : jours de fraîcheur par tranches (E13), avarié, ou gâté pour
/// ce qui ne se mange pas (A7). L'âge est celui de la dernière fois que le serveur l'a vu.
pub fn infobulle(host: &dyn Host, stack: &ItemStack) -> Option<Text> {
    if !module_actif() {
        return None;
    }
    let (cle, args) = ligne(&stack.item().id(host), lu(stack))?;
    Some(Text::translate(
        format!("infobulle.realistic_survival.{cle}"),
        args.into_iter().map(Text::literal).collect(),
    ))
}

/// La ligne « Congelé » de l'infobulle d'un aliment congelé, d'après sa marque.
pub fn infobulle_congele(host: &dyn Host, stack: &ItemStack) -> Option<Text> {
    if !congele(stack) {
        return None;
    }
    let cle = cle_congele(&stack.item().id(host), lu(stack)?.age);
    Some(Text::translate(format!("infobulle.realistic_survival.{cle}"), vec![]))
}

/// La ligne « Congelé » selon l'aliment : à dégeler avant de le manger, déjà avarié, ou ce qui ne se
/// mange pas (grain, œufs, citrouille).
fn cle_congele(id: &str, age: f32) -> &'static str {
    if !comestible(id) {
        "fraicheur_congele_garde"
    } else if conservation::avarie(id, age) {
        "fraicheur_congele_avarie"
    } else {
        "fraicheur_congele"
    }
}

// ---------------------------------------------------------------- température au titre du conteneur

/// La température du conteneur ouvert, reçue du serveur à chaque tic du joueur local.
static TEMPERATURE_RECUE: Mutex<Option<f32>> = Mutex::new(None);

/// `player_tick_pre`, côté client, pour le joueur local : la température du conteneur ouvert.
pub fn tic_client(host: &mut dyn mod_api::ClientHost, player: PlayerRef) {
    if host.local_player().map(|l| l.uuid()) != Some(player.uuid()) {
        return;
    }
    let recu = match etat::CONTENEUR.get_existing(host.attachments(), mod_api::Holder::Player(player.uuid())) {
        Ok(Some(t)) => t.filter(|t| t.is_finite()),
        _ => None,
    };
    *etat::verrou(&TEMPERATURE_RECUE) = recu;
}

/// Le joueur quitte le monde : plus de température reçue.
pub fn oublier_client() {
    *etat::verrou(&TEMPERATURE_RECUE) = None;
}

/// Les menus dont le jeu écrit le titre en haut à gauche (8, 6) : coffres, tonneaux, grands
/// coffres, boîtes de Shulker, entonnoirs. Les autres (four, distributeur) le centrent : le mod n'y
/// écrit rien.
fn titre_a_gauche(menu: &str) -> bool {
    menu.starts_with("minecraft:generic_9x") || matches!(menu, "minecraft:shulker_box" | "minecraft:hopper")
}

/// La clé du mot qui dit le régime d'un conteneur : congélation, réfrigéré, cave, tempéré, chaud.
fn cle_du_regime(t: f32) -> &'static str {
    match conservation::regime(t) {
        conservation::Regime::Congelation => "conteneur_congelation",
        conservation::Regime::Refrigerateur => "conteneur_refrigere",
        conservation::Regime::Cave => "conteneur_cave",
        conservation::Regime::Tempere => "conteneur_tempere",
        conservation::Regime::Chaud => "conteneur_chaud",
    }
}

/// La température affichée et ses chiffres après la virgule : aucun chiffre si l'arrondi au degré
/// reste dans le même régime ; une décimale sinon ; et dans les 0,05 °C d'un seuil ouvert (−0,03 °C,
/// 8,03 °C, 14,03 °C, 26,03 °C), on décale d'un dixième du bon côté pour ne jamais afficher un
/// chiffre qui contredit le régime (contre-revue FROID-m1).
fn affichage_temperature_titre(t: f32) -> (f32, usize) {
    let r = conservation::regime(t);
    if conservation::regime(t.round()) == r {
        return (t, 0);
    }
    let dix = (t * 10.0).round() / 10.0;
    if conservation::regime(dix) == r {
        return (dix, 1);
    }
    let decale = if r == conservation::Regime::Congelation { -0.1 } else { dix + 0.1 };
    (decale, 1)
}

/// `screen_render_foreground` : sur un coffre ouvert, sa température écrite après son titre, de la
/// couleur du titre du jeu (« Coffre · 3 °C · réfrigéré »). Quand le titre est trop long, le régime
/// (ou tout le texte) passe au bout de la ligne « Inventaire » ; et s'il ne tient pas là non plus,
/// rien ne s'écrit plutôt que de déborder du panneau.
pub fn titre_du_conteneur(host: &dyn mod_api::ClientHost, draw: &mut dyn mod_api::DrawContext, s: &mod_api::ScreenView<'_>) {
    let (Some(menu), Some(titre)) = (s.menu, s.title) else { return };
    if !titre_a_gauche(menu) {
        return;
    }
    let Some(t) = *etat::verrou(&TEMPERATURE_RECUE) else { return };
    let [ix, iy, largeur, hauteur] = s.rect;
    let Ok(w_titre) = host.text_width(titre) else { return };
    let (t_affichee, chiffres) = affichage_temperature_titre(t);
    let degres = Text::literal(crate::jeu::langue::client(host).nombre(t_affichee, chiffres));
    let regime = || Text::translate(format!("message.realistic_survival.{}", cle_du_regime(t)), vec![]);
    let cle = |c: &str| format!("message.realistic_survival.{c}");
    let largeur_de = |texte: &Text| host.text_width(texte).map_or(f32::INFINITY, |w| w as f32);
    let x_titre = ix + 8.0 + w_titre as f32;
    let place_titre = ix + largeur - 8.0 - x_titre;
    let y_inventaire = iy + hauteur - 94.0;
    let droite = ix + largeur - 8.0;
    let longue = Text::translate(cle("conteneur_titre"), vec![degres.clone(), regime()]);
    let courte = Text::translate(cle("conteneur_temperature"), vec![degres.clone()]);
    let mut ecrire = |texte: Text, x: f32, y: f32| {
        let _ = draw.gui_paint(&[mod_api::GuiDraw::Text { text: texte, x: x as i32, y: y as i32, color: 0xFF40_4040, shadow: false }]);
    };
    if largeur_de(&longue) <= place_titre {
        ecrire(longue, x_titre, iy + 6.0);
        return;
    }
    // Le libellé « Inventaire » occupe le début de sa ligne : on écrit au bout, s'il reste la place.
    let w_inventaire = largeur_de(&Text::translate("container.inventory", vec![]));
    let place_inventaire = largeur - 16.0 - w_inventaire - 8.0;
    if largeur_de(&courte) <= place_titre {
        ecrire(courte, x_titre, iy + 6.0);
        let mot = regime();
        let w = largeur_de(&mot);
        if w <= place_inventaire {
            ecrire(mot, droite - w, y_inventaire);
        }
        return;
    }
    let ligne = Text::translate(cle("conteneur_ligne"), vec![degres, regime()]);
    let w = largeur_de(&ligne);
    if w <= place_inventaire {
        ecrire(ligne, droite - w, y_inventaire);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(age: f32) -> Option<Marque> {
        Some(Marque { age, ..Marque::fraiche(0) })
    }

    #[test]
    fn une_temperature_de_glaciere_ne_suit_pas_l_aliment_au_desert() {
        // P5-E-M1 : sorti de la glacière (-5 °C) et rangé au désert (40 °C) dans la minute.
        let glaciere = Marque { age: 1.0, t: Some(-5.0), ..Marque::fraiche(0) };
        let v = |age, gel| Vieilli { age, gel, degel: 0.0 };
        assert!(a_reecrire("minecraft:beef", &glaciere, &v(1.0, 0.0), 40.0, false, true), "la vitesse change");
        assert!(!a_reecrire("minecraft:beef", &glaciere, &v(1.0, 0.0), -2.0, false, true), "même régime, même âge");
        assert!(a_reecrire("minecraft:beef", &glaciere, &v(1.02, 0.0), -2.0, false, true), "l'âge a bougé");
        let tiede = Marque { t: Some(20.0), ..glaciere };
        assert!(!a_reecrire("minecraft:beef", &tiede, &v(1.0, 0.0), 22.0, false, true));
        assert!(a_reecrire("minecraft:beef", &Marque { t: None, ..glaciere }, &v(1.0, 0.0), 22.0, false, true));
        assert!(a_reecrire("minecraft:beef", &glaciere, &v(1.0, 7.0), -2.0, false, true), "il s'est congelé");
        // Même vitesse (réfrigérateur), mais sorti du froid : il doit noter la température pour dégeler.
        let congele = Marque { gel: 7.0, ..glaciere };
        assert!(a_reecrire("minecraft:beef", &congele, &v(1.0, 7.0), 3.0, true, true), "sorti du froid");
        assert!(!a_reecrire("minecraft:beef", &congele, &v(1.0, 7.0), -3.0, true, true), "toujours au froid");
        // Une marque d'avant le reflet : réécrite pour le prendre.
        assert!(a_reecrire("minecraft:beef", &congele, &v(1.0, 7.0), -3.0, false, true), "sans reflet");
        // Le dégel avance : noté dans le sac, pas dans les mains.
        let degele = Vieilli { age: 1.0, gel: 7.0, degel: 1.2 };
        let au_chaud = Marque { t: Some(20.0), ..congele };
        assert!(a_reecrire("minecraft:beef", &au_chaud, &degele, 20.0, true, true), "dégel du sac");
        assert!(!a_reecrire("minecraft:beef", &au_chaud, &degele, 20.0, true, false), "dégel des mains");
        // Congelé, passer de 20 à 12 °C ne réécrit rien : seul 0 °C compte.
        assert!(!a_reecrire("minecraft:beef", &au_chaud, &v(1.0, 7.0), 12.0, true, false));
    }

    #[test]
    fn un_aliment_tenu_vieillit_jusqu_au_depart_avant_la_reconnexion() {
        // P5-E-M1 : tenu deux jours (48 000 tics) à 20 °C, puis le joueur part.
        let tenu = Marque { age: 0.5, t: Some(20.0), ..Marque::fraiche(1_000) };
        let depart = depart_du_sac([Marque { vu: 49_000, ..tenu }, Marque { vu: 30_000, ..tenu }].into_iter());
        assert_eq!(depart, Some((49_000, Some(20.0))));
        let r = rattraper("minecraft:beef", tenu, depart);
        assert_eq!(r.vu, 49_000);
        assert!((r.age - 2.5).abs() < 1e-3, "{}", r.age);
        // sans départ connu, ou une marque plus récente que le départ : rien ne change
        assert_eq!(rattraper("minecraft:beef", tenu, None), tenu);
        assert_eq!(rattraper("minecraft:beef", tenu, Some((500, Some(20.0)))), tenu);
        // un aliment sans température notée prend celle du départ
        let sans_t = Marque { t: None, ..tenu };
        assert_eq!(rattraper("minecraft:beef", sans_t, depart).t, Some(20.0));
    }

    #[test]
    fn l_infobulle_ne_dit_que_ce_que_le_serveur_a_marque() {
        assert_eq!(ligne("minecraft:beef", None), None);
        assert_eq!(ligne("minecraft:beef", m(1.5)), Some(("fraicheur_jour", vec!["1".into()])));
        assert_eq!(ligne("minecraft:beef", m(0.0)), Some(("fraicheur_jours", vec!["3".into()])));
        assert_eq!(ligne("minecraft:beef", m(2.5)), Some(("fraicheur_moins_d_un_jour", vec![])));
        assert_eq!(ligne("minecraft:beef", m(9.0)), Some(("fraicheur_avarie", vec![])));
        assert_eq!(ligne("minecraft:wheat", m(90.0)), Some(("fraicheur_compost", vec![])));
        assert_eq!(ligne("realistic_survival:preserves", m(3.0)), Some(("fraicheur_jours", vec!["115".into()])));
        assert_eq!(ligne("minecraft:stone", m(0.0)), None);
    }

    #[test]
    fn une_marque_d_avant_le_degel_se_lit_et_se_reecrit() {
        // Une marque d'une sauvegarde d'avant le 17/12/2026 : `gel` sans `degel`.
        let mut c = Compound::new();
        c.insert("age".into(), Tag::Float(0.7f32.to_bits()));
        c.insert("vu".into(), Tag::Long(42));
        c.insert("t".into(), Tag::Float((-4.0f32).to_bits()));
        c.insert("gel".into(), Tag::Float(9.0f32.to_bits()));
        let m = marque_lue(&c).expect("marque lue");
        assert_eq!((m.age, m.vu, m.t, m.gel, m.degel), (0.7, 42, Some(-4.0), 9.0, 0.0));
        assert!(gele(m.gel));
        // Réécrite, elle garde tout et note le dégel ; relue, elle est la même.
        let n = Marque { degel: 1.5, ..m };
        assert_eq!(marque_lue(&donnees_de(&n)), Some(n));
        // Un aliment jamais froid n'écrit ni `gel` ni `degel`.
        let frais = donnees_de(&Marque::fraiche(3));
        assert!(!frais.contains_key(&"gel".into()) && !frais.contains_key(&"degel".into()));
        // Des heures hostiles (NaN, négatives, démesurées) se lisent et s'écrivent bornées.
        c.insert("gel".into(), Tag::Float(f32::NAN.to_bits()));
        c.insert("degel".into(), Tag::Float(1e30f32.to_bits()));
        let h = marque_lue(&c).unwrap();
        assert_eq!((h.gel, h.degel), (0.0, conservation::HEURES_POUR_DEGELER));
        let ecrite = marque_lue(&donnees_de(&Marque { gel: 1e30, degel: -3.0, ..m })).unwrap();
        assert!(ecrite.gel <= 10_000.0 && ecrite.degel == 0.0);
        // Une marque écrite à la main, en entiers, se lit.
        let mut e = Compound::new();
        e.insert("vu".into(), Tag::Int(5));
        e.insert("age".into(), Tag::Int(2));
        e.insert("gel".into(), Tag::Byte(8));
        e.insert("t".into(), Tag::Short(-3));
        let m_e = marque_lue(&e).unwrap();
        assert_eq!((m_e.age, m_e.gel, m_e.t), (2.0, 8.0, Some(-3.0)));
        // Sans date, pas de marque.
        c.remove(&"vu".into());
        assert_eq!(marque_lue(&c), None);
    }

    #[test]
    fn un_vieux_gel_revenu_au_chaud_n_est_pas_congele() {
        // Avant le 17/12/2026, `gel` ne retombait jamais : un aliment passé 6 heures au froid puis
        // revenu au chaud (température notée 20 °C) se mangeait. Il n'est pas congelé au chargement.
        let mut c = Compound::new();
        c.insert("vu".into(), Tag::Long(1));
        c.insert("t".into(), Tag::Float(20.0f32.to_bits()));
        c.insert("gel".into(), Tag::Float(8.0f32.to_bits()));
        assert_eq!(marque_lue(&c).unwrap().gel, 0.0);
        // Resté au froid (température notée sous 0 °C) : congelé.
        c.insert("t".into(), Tag::Float((-3.0f32).to_bits()));
        assert!(gele(marque_lue(&c).unwrap().gel));
        // Une marque de la version 2 garde son gel, quelle que soit sa température notée.
        c.insert("t".into(), Tag::Float(20.0f32.to_bits()));
        c.insert("v".into(), Tag::Int(VERSION));
        assert!(gele(marque_lue(&c).unwrap().gel));
        assert!(donnees_de(&Marque::fraiche(0)).contains_key(&"v".into()));
    }

    #[test]
    fn le_reflet_vient_avec_le_gel_et_part_sans_trace() {
        let mut p = Compound::new();
        p.insert("minecraft:custom_data".into(), Tag::Compound(Compound::new()));
        let avec = patch_avec_reflet(&p, true).expect("le reflet vient");
        assert_eq!(avec.get(&REFLET.into()), Some(&Tag::Byte(1)));
        assert!(avec.contains_key(&"minecraft:custom_data".into()));
        assert_eq!(patch_avec_reflet(&avec, true), None, "déjà là");
        let sans = patch_avec_reflet(&avec, false).expect("le reflet part");
        assert_eq!(sans, p, "plus aucune trace du reflet");
        assert_eq!(patch_avec_reflet(&p, false), None, "rien à ôter");
        // Un retrait du reflet posé ailleurs ne l'emporte pas sur le gel.
        let mut r = p.clone();
        r.insert(format!("!{REFLET}").as_str().into(), Tag::Compound(Compound::new()));
        r.insert(REFLET.into(), Tag::Byte(1));
        let corrige = patch_avec_reflet(&r, true).expect("le retrait part");
        assert!(!corrige.contains_key(&format!("!{REFLET}").as_str().into()));
    }

    #[test]
    fn la_ligne_congele_suit_l_aliment() {
        assert_eq!(cle_congele("minecraft:beef", 0.5), "fraicheur_congele");
        assert_eq!(cle_congele("minecraft:potato", 99.0), "fraicheur_congele_avarie");
        assert_eq!(cle_congele("minecraft:wheat", 0.0), "fraicheur_congele_garde");
    }

    #[test]
    fn le_titre_dit_la_temperature_et_le_regime() {
        assert_eq!(cle_du_regime(-6.0), "conteneur_congelation");
        assert_eq!(cle_du_regime(0.0), "conteneur_refrigere");
        assert_eq!(cle_du_regime(8.0), "conteneur_refrigere");
        assert_eq!(cle_du_regime(12.0), "conteneur_cave");
        assert_eq!(cle_du_regime(20.0), "conteneur_tempere");
        assert_eq!(cle_du_regime(30.0), "conteneur_chaud");
        // L'arrondi ne contredit jamais le régime : une décimale près d'un seuil, et jamais
        // « 0,0 °C · congélation » ni « 8,0 °C · cave » dans les 0,05 °C d'un seuil (FROID-m1).
        assert_eq!(affichage_temperature_titre(-6.2).1, 0);
        assert_eq!(affichage_temperature_titre(3.4).1, 0);
        assert_eq!(affichage_temperature_titre(7.6).1, 0);
        assert_eq!(affichage_temperature_titre(-0.3), (-0.3, 1));
        assert_eq!(affichage_temperature_titre(8.3), (8.3, 1));
        assert_eq!(affichage_temperature_titre(14.4), (14.4, 1));
        assert_eq!(affichage_temperature_titre(26.2), (26.2, 1));
        for &t in &[-0.03_f32, -0.001, 8.03, 14.03, 26.03] {
            let (affiche, chiffres) = affichage_temperature_titre(t);
            assert_eq!(chiffres, 1, "une décimale attendue pour {t}");
            assert_eq!(
                conservation::regime(affiche),
                conservation::regime(t),
                "la valeur affichée {affiche} doit rester dans le régime de {t}"
            );
        }
        assert!(titre_a_gauche("minecraft:generic_9x3") && titre_a_gauche("minecraft:generic_9x6"));
        assert!(titre_a_gauche("minecraft:shulker_box") && !titre_a_gauche("minecraft:furnace"));
    }

    #[test]
    fn deux_piles_congelees_a_dates_differentes_s_alignent_pour_s_empiler() {
        // Deux piles congelées avec le même âge mais des `(vu, t)` différents doivent être
        // détectées pour réécriture afin que leurs `donnees_de` coïncident (FROID-M2).
        let v = Vieilli { age: 0.05, gel: conservation::HEURES_POUR_GELER, degel: 0.0 };
        let m_a = Marque::apres(v, 6_000, Some(-5.1));
        let m_b = Marque::apres(v, 12_000, Some(-4.9));
        assert!(congeles_a_aligner(&[(Some(m_a), v), (Some(m_b), v)]));
        assert_ne!(donnees_de(&m_a), donnees_de(&m_b));

        // Une fois réécrites au même instant/lieu, les marques sont identiques et ne redéclenchent plus.
        let aligne_a = Marque::apres(v, 12_000, Some(-5.0));
        let aligne_b = Marque::apres(v, 12_000, Some(-5.0));
        assert_eq!(donnees_de(&aligne_a), donnees_de(&aligne_b));
        assert!(!congeles_a_aligner(&[(Some(aligne_a), v), (Some(aligne_b), v)]));

        // Deux âges distincts ne déclenchent pas d'alignement inutile.
        let v2 = Vieilli { age: 1.5, ..v };
        assert!(!congeles_a_aligner(&[(Some(m_a), v), (Some(Marque::apres(v2, 12_000, Some(-4.9))), v2)]));
    }

    #[test]
    fn les_heures_de_gel_partiel_declenchent_la_reecriture() {
        // Une heure dans un coffre à −5 °C vieillit l'aliment de moins de 0,01 jour (ECART_REECRITURE),
        // mais accumule 1 h de gel : la marque doit être réécrite pour ne pas la perdre (FROID-m2).
        let avant = Marque { age: 0.0, vu: 0, t: Some(-5.0), gel: 0.0, degel: 0.0 };
        let apres = Vieilli { age: 0.008, gel: 1.0, degel: 0.0 };
        assert!(a_reecrire("minecraft:beef", &avant, &apres, -5.0, false, true));
        // Une fois congelé (gel plafonné à 6 h), pas de réécriture inutile au même régime.
        let f = Vieilli { age: 0.05, gel: conservation::HEURES_POUR_GELER, degel: 0.0 };
        let deja = Marque::apres(f, 6_000, Some(-5.0));
        assert!(!a_reecrire("minecraft:beef", &deja, &f, -5.0, module_actif(), true));
    }

    #[test]
    fn rattraper_ne_deborde_pas_sur_dates_extremes() {
        // Une marque hostile `vu = i64::MIN` ne doit pas paniquer en debug sur `fin - m.vu` (FROID-m5).
        let hostile = Marque { age: 0.0, vu: i64::MIN, t: Some(20.0), gel: 0.0, degel: 0.0 };
        let r = rattraper("minecraft:beef", hostile, Some((1000, Some(20.0))));
        assert_eq!(r.vu, 1000);
        assert!(r.age.is_finite());
    }
}
