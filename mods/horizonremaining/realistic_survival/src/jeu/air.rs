//! La qualité de l'air (lot C, 15/12/2026 ; cahier §8.4) : ce que le joueur respire, le masque
//! filtrant, le casque de scaphandre et ses bouteilles, la pompe à air.
//!
//! L'air d'une pièce close est tenu par la zone de chaleur du joueur (`jeu::thermique`, une seule
//! détection des pièces, un air partagé entre les zones) ; ce module lui donne l'air du lieu chaque
//! seconde et, toutes les 10 s, les plantes éclairées et les occupants, et éteint les feux qui
//! s'étouffent. Sans zone (modèle d'habitat simple, habitat coupé), seul l'air du lieu compte.
//!
//! Tout se décide côté serveur : usure du masque, air des bouteilles, remplissage à la pompe.
//! Les messages sont des clés traduites (`message.realistic_survival.<clé>`).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::{
    EquipmentSlot, Hand, Host, ItemPlace, ItemStack, LevelRef, LightLayer, LivingRef, PlayerRef, ServerHost, Tag, Text,
};

use crate::domaine::air::{self as regles, Cause, Monde, Reveil, Stade};
use crate::domaine::reglages::{Difficulte, Reglages};
use crate::domaine::thermique::{nom_de_table, source_du_nom};
use crate::jeu::bouilloire::{etat_texte, poser};
use crate::jeu::contenu::accepte;
use crate::jeu::eau::{composant, dire, donnees_changees, message, remplacer, son};
use crate::jeu::etat::{self, verrou};
use crate::jeu::lecture::bloc_a;
use crate::jeu::serveur::{
    couper_regeneration, degats, effet, effet_pour, effet_visible, journal_une_fois, ralentir_regeneration,
};
use crate::jeu::thermique as jeu_thermique;

pub const MASQUE: &str = "realistic_survival:filter_mask";
pub const SCAPHANDRE: &str = "realistic_survival:diving_helmet";
pub const BOUTEILLE: &str = "realistic_survival:air_tank";
pub const POMPE: &str = "realistic_survival:air_pump";
/// Le type de dégâts de l'air (revue E4) : « mort étouffé ». La noyade du jeu le remplace si le
/// type manque.
pub const ASPHYXIE: &str = "realistic_survival:asphyxie";
/// Le compteur de filtrage du masque, gardé dans l'objet (revue S8).
const CLE_FILTRAGE: &str = "realistic_survival:filtrage";

/// Le module air est-il allumé ? Coupé, l'air est toujours bon et les objets de l'air ne font rien.
pub fn module_actif() -> bool {
    etat::reglages().modules.air
}

/// Ce que le mod retient de la respiration d'un joueur.
#[derive(Clone, Copy, Debug)]
struct Souffle {
    /// Air que le corps sent : il suit l'air respiré en 30 s au plus.
    senti: f32,
    /// Air respiré à la dernière seconde (masque et scaphandre compris), air du lieu ou de la pièce.
    respire: f32,
    ici: f32,
    /// Dans une pièce close pour l'air.
    close: bool,
    stade: Stade,
    cause: Cause,
    /// Plantes autour de la tête, comptées toutes les 10 s.
    plantes: u32,
    /// Secondes de filtrage du masque depuis son dernier point d'usure ; `None` : à relire dans
    /// l'objet.
    filtrage: Option<u32>,
    /// Part de seconde d'air due à la bouteille (Respiration).
    reste_puisage: f32,
    /// Bulles que le mod tient à chaque tic (plus d'air, ou scaphandre sous l'eau) ; `None` : le
    /// jeu les gère.
    bulles: Option<i32>,
    alarme: bool,
    vides_dit: bool,
    /// Le joueur est dans l'End (pour le message d'arrivée).
    dans_l_end: bool,
    /// Une lanterne était tenue à la dernière seconde, et la seconde où elle a parlé.
    lanterne: bool,
    lanterne_dit: u32,
    /// Secondes depuis l'arrivée, pour les effets « par moments » et les relevés.
    secondes: u32,
}

impl Default for Souffle {
    fn default() -> Self {
        Souffle {
            senti: 100.0,
            respire: 100.0,
            ici: 100.0,
            close: false,
            stade: Stade::Bon,
            cause: Cause::Oxygene,
            plantes: 0,
            filtrage: None,
            reste_puisage: 0.0,
            bulles: None,
            alarme: false,
            vides_dit: false,
            dans_l_end: false,
            lanterne: false,
            lanterne_dit: 0,
            secondes: 0,
        }
    }
}

static SOUFFLES: LazyLock<Mutex<HashMap<u128, Souffle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DERNIERS_GESTES: LazyLock<Mutex<HashMap<u128, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// Fours, fumoirs et hauts fourneaux étouffés que la zone d'un joueur a vus au dernier relevé, et
/// leur niveau : ils restent éteints chaque seconde jusqu'au relevé suivant, dans ce niveau-là
/// seulement (P5-C-M2).
type FoursEtouffes = HashMap<u128, (LevelRef, Vec<[i32; 3]>)>;
static FOURS: LazyLock<Mutex<FoursEtouffes>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn souffles() -> MutexGuard<'static, HashMap<u128, Souffle>> {
    verrou(&SOUFFLES)
}

fn derniers_gestes() -> MutexGuard<'static, HashMap<u128, i64>> {
    verrou(&DERNIERS_GESTES)
}

fn fours() -> MutexGuard<'static, FoursEtouffes> {
    verrou(&FOURS)
}

fn tete_et_pieds(position: [f64; 3]) -> ([i32; 3], [i32; 3]) {
    let tete = [position[0].floor() as i32, (position[1] + 1.2).floor() as i32, position[2].floor() as i32];
    (tete, [tete[0], tete[1] - 1, tete[2]])
}

/// Les dégâts de l'air, du type « asphyxie », ou de noyade si le type manque au registre (V-M1).
fn blesser(host: &mut dyn ServerHost, living: LivingRef, montant: f32, r: &Reglages) {
    let type_d = if super::serveur::type_degats_existe(host, ASPHYXIE) {
        ASPHYXIE
    } else {
        "minecraft:drown"
    };
    degats(host, living, type_d, montant, r);
}

fn blesser_sans_facteur(host: &mut dyn ServerHost, living: LivingRef, montant: f32) {
    let type_d = if super::serveur::type_degats_existe(host, ASPHYXIE) {
        ASPHYXIE
    } else {
        "minecraft:drown"
    };
    let _ = living.entity().hurt(host, type_d, montant, None, None);
}

// ---------------------------------------------------------------- chaque tic

/// Chaque tic : les bulles que le mod tient (plus d'air hors de l'eau, scaphandre sous l'eau).
pub fn maintenir(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(b) = souffles().get(&player.uuid()).and_then(|s| s.bulles) else { return };
    let _ = player.entity().set_air_supply(host, b.max(0));
}

// ---------------------------------------------------------------- chaque seconde

/// Une seconde de respiration d'un joueur (après `serveur::tick_joueur`, qui a fait avancer sa zone).
pub fn seconde(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    let entite = player.entity();
    // La régénération ralentie se décide chaque seconde, même quand l'air ne compte pas.
    ralentir_regeneration(entite.id(), uuid, false);
    if !module_actif() || player.is_spectator(host).unwrap_or(false) || player.is_creative(host).unwrap_or(false) {
        souffles().remove(&uuid);
        fours().remove(&uuid);
        return;
    }
    let (Some(level), Some(position), Some(living)) = (player.level(host), entite.position(host), host.living(entite))
    else {
        return;
    };
    let (tete, pieds) = tete_et_pieds(position);
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    let monde = Monde::de_la_dimension(&dimension);
    let mut s = souffles().get(&uuid).copied().unwrap_or_default();
    s.secondes = s.secondes.wrapping_add(1);
    let releve = (s.secondes + (uuid % 10) as u32) % 10 == 1;
    if releve {
        s.plantes = jeu_thermique::plantes_autour(uuid, &dimension, tete, regles::RAYON_PLANTES)
            .unwrap_or_else(|| plantes_du_monde(host, level, tete));
    }
    let biome = level.biome_at(host, tete).unwrap_or_default();
    let dehors = regles::air_du_lieu(monde, &biome, tete[1], s.plantes);
    let tic = etat::game_time();
    let (ici, close) = match jeu_thermique::seconde_d_air(uuid, &dimension, tete, pieds, dehors, tic) {
        Some(a) if a.qualite.is_finite() => (a.qualite, a.close),
        _ => (dehors, false),
    };
    if releve {
        regarder_la_zone(host, player, level, &dimension);
    }
    garder_les_fours_eteints(host, uuid, level);
    // L'arrivée dans l'End : le corps a 30 s pour réagir (revue E2).
    let dans_l_end = monde == Monde::End;
    if dans_l_end && !s.dans_l_end {
        dire(host, player, "air_end", vec![]);
    }
    s.dans_l_end = dans_l_end;
    s.ici = ici;
    s.close = close;
    let sous_l_eau = entite.is_under_water(host).unwrap_or(false);
    let cause = Cause::ici(monde, close);
    s.cause = cause;

    // Le masque filtre la fumée et le soufre sous 80 % ; son charbon s'use d'un point par minute
    // de filtrage, compteur gardé dans le masque (revue S8).
    let porte = living.equipment(host, EquipmentSlot::Head);
    let id_tete = porte.as_ref().map(|p| p.item().id(host)).unwrap_or_default();
    let masque = porte.as_ref().filter(|p| id_tete == MASQUE && p.damage() < regles::USURE_MASQUE);
    let mut respire = ici;
    if let Some(m) = masque
        && !sous_l_eau
        && regles::masque_utile(ici, cause)
    {
        respire = regles::air_respire(ici, cause, true);
        let avant = s.filtrage.unwrap_or_else(|| filtrage_du_masque(m));
        let (compteur, usure) = regles::filtrer(avant);
        s.filtrage = Some(compteur);
        if usure > 0 || compteur % regles::ECRITURE_FILTRAGE == 0 {
            let mut neuf = donnees_changees(m, |d| {
                d.insert(CLE_FILTRAGE.into(), Tag::Int(compteur as i32));
            })
            .unwrap_or_else(|| m.clone());
            let total = neuf.damage().saturating_add(usure).min(regles::USURE_MASQUE);
            neuf.set_damage(total);
            let place = ItemPlace::PlayerSlot { player: uuid, slot: 103 };
            if !remplacer(host, &place, neuf.clone()) {
                let _ = living.set_equipment(host, EquipmentSlot::Head, Some(neuf));
            }
            if total >= regles::USURE_MASQUE {
                dire(host, player, "masque_use", vec![]);
            }
        }
    } else if id_tete != MASQUE {
        s.filtrage = None;
    }

    // Le casque de scaphandre puise dans les bouteilles sous 60 % d'air ou sous l'eau.
    let mut puise = false;
    if id_tete == SCAPHANDRE && regles::scaphandre_puise(respire, sous_l_eau) {
        let respiration = porte.as_ref().is_some_and(a_respiration);
        let (n, reste) = regles::puisage(respiration, s.reste_puisage);
        match puiser(host, uuid, n) {
            Some(restant) => {
                puise = true;
                s.reste_puisage = reste;
                s.vides_dit = false;
                respire = 100.0;
                if restant <= regles::ALARME_BOUTEILLE && !s.alarme {
                    s.alarme = true;
                    dire(host, player, "bouteille_alarme", vec![]);
                    son(host, player, "minecraft:block.note_block.bell");
                } else if restant > regles::ALARME_BOUTEILLE {
                    s.alarme = false;
                }
            }
            None if !s.vides_dit => {
                s.vides_dit = true;
                dire(host, player, "bouteilles_vides", vec![]);
            }
            None => {}
        }
    }
    s.respire = respire;

    // Sous l'eau sans scaphandre, le jeu compte ses bulles : l'air du lieu n'y ajoute rien.
    if !sous_l_eau {
        s.senti = regles::air_senti(s.senti, respire, 1.0);
    }
    let stade = if sous_l_eau { Stade::Bon } else { Stade::avec_marge(s.senti, s.stade) };
    if stade > s.stade
        && let Some(cle) = stade.annonce()
    {
        dire(host, player, cle, vec![message(cause.conseil(), vec![])]);
    } else if stade == Stade::Bon && s.stade >= Stade::Vicie {
        dire(host, player, "air_revenu", vec![]);
    }
    let ancien = s.stade;
    s.stade = stade;

    // Les bulles : pleines sous l'eau avec le scaphandre ; vidées comme sous l'eau quand il n'y a
    // plus d'air, puis l'asphyxie (2 points par seconde, comme la noyade du jeu).
    let r = etat::reglages();
    s.bulles = if puise && sous_l_eau {
        entite.max_air_supply(host)
    } else if stade == Stade::PlusDAir {
        let mut b = s.bulles.or_else(|| entite.air_supply(host)).unwrap_or(300) - 20;
        if b <= -20 {
            blesser(host, living, 2.0, &r);
            b = 0;
        }
        Some(b)
    } else {
        None
    };

    appliquer_effets(host, player, living, stade, cause, s.secondes, &r);
    tenir_la_lanterne(host, player, living, &mut s, ancien);
    remplir_a_la_pompe(host, player, living, level, tete, pieds);
    souffles().insert(uuid, s);
}

/// Le compteur de filtrage écrit dans le masque, 0 s'il n'y en a pas.
fn filtrage_du_masque(m: &ItemStack) -> u32 {
    match composant(m, "minecraft:custom_data") {
        Some(Tag::Compound(c)) => match c.get(&CLE_FILTRAGE.into()) {
            Some(Tag::Int(v)) => (*v).clamp(0, regles::SECONDES_PAR_POINT_DE_MASQUE as i32 - 1) as u32,
            _ => 0,
        },
        _ => 0,
    }
}

/// Durée des effets de l'air qui montrent leur icône (revue E7) : un peu plus de 10 s, pour que
/// l'icône ne clignote pas.
const DUREE_ICONE: i32 = 210;

#[allow(clippy::too_many_arguments)]
fn appliquer_effets(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    living: LivingRef,
    stade: Stade,
    cause: Cause,
    secondes: u32,
    r: &Reglages,
) {
    let e = regles::effets(stade, cause);
    let uuid = player.uuid();
    if e.fatigue > 0 {
        effet_visible(host, living, "minecraft:mining_fatigue", e.fatigue as i32 - 1, DUREE_ICONE);
    }
    if e.faiblesse > 0 {
        effet_visible(host, living, "minecraft:weakness", e.faiblesse as i32 - 1, DUREE_ICONE);
    }
    if e.lenteur > 0 {
        effet_visible(host, living, "minecraft:slowness", e.lenteur as i32 - 1, DUREE_ICONE);
    }
    // « Par moments » : 4 secondes sur 10.
    let moment = secondes % 10 < 4;
    if e.nausee && moment {
        effet(host, living, "minecraft:nausea", 0);
    }
    if e.obscurite && moment {
        effet(host, living, "minecraft:darkness", 0);
    }
    if e.sprint_interdit {
        etat::modifier_memoire(uuid, |m| m.sprint_interdit = true);
    }
    // Régénération deux fois plus lente : un soin sur deux refusé (revue F6, `serveur::soin_refuse`).
    if e.regeneration_coupee {
        couper_regeneration(player.entity().id(), uuid, true);
    } else if e.regeneration_ralentie {
        ralentir_regeneration(player.entity().id(), uuid, true);
    }
    // Asphyxie : un demi-cœur toutes les 4 s.
    if e.degats && secondes.is_multiple_of(4) {
        blesser(host, living, 1.0, r);
    }
}

/// Une lanterne tenue montre l'air par sa flamme : quand on la prend en main, puis quand le stade
/// change, 15 s au plus souvent (revue E9).
fn tenir_la_lanterne(host: &mut dyn ServerHost, player: PlayerRef, living: LivingRef, s: &mut Souffle, ancien: Stade) {
    let tenue = [Hand::Main, Hand::Off]
        .into_iter()
        .filter_map(|h| living.hand_item(host, h))
        .any(|st| matches!(st.item().id(host).as_str(), "minecraft:lantern" | "minecraft:soul_lantern"));
    let prise = tenue && !s.lanterne;
    let change = tenue && s.stade != ancien && s.secondes.wrapping_sub(s.lanterne_dit) >= 15;
    s.lanterne = tenue;
    if prise || change {
        s.lanterne_dit = s.secondes;
        dire(host, player, s.stade.flamme(), vec![]);
    }
}

/// Les secondes d'air de chaque bouteille de l'inventaire (main secondaire d'abord, puis la barre
/// et le sac), avec leur place.
fn bouteilles(host: &mut dyn ServerHost, uuid: u128) -> Vec<(ItemPlace, ItemStack, u32)> {
    std::iter::once(-106)
        .chain(0..36)
        .map(|slot| ItemPlace::PlayerSlot { player: uuid, slot })
        .filter_map(|place| {
            let stack = place.stack(host)?;
            if stack.item().id(host) != BOUTEILLE || stack.count() != 1 {
                return None;
            }
            let air = regles::SECONDES_BOUTEILLE.saturating_sub(stack.damage());
            Some((place, stack, air))
        })
        .collect()
}

/// Le casque puise `n` secondes d'air dans la première bouteille non vide. Rend l'air qui reste
/// dans toutes les bouteilles, `None` s'il n'y en a plus (revue F14 : pas d'air offert sans
/// bouteille, même quand `n` vaut 0).
fn puiser(host: &mut dyn ServerHost, uuid: u128, n: u32) -> Option<u32> {
    let toutes = bouteilles(host, uuid);
    let airs: Vec<u32> = toutes.iter().map(|(_, _, a)| *a).collect();
    let (k, restant) = regles::puiser_dans(&airs, n)?;
    let (place, stack, air) = &toutes[k];
    let prend = n.min(*air);
    if prend > 0 {
        let mut b = stack.clone();
        b.set_damage(stack.damage().saturating_add(prend).min(regles::SECONDES_BOUTEILLE));
        if !remplacer(host, place, b) {
            return None;
        }
    }
    Some(restant)
}

/// L'enchantement Respiration est-il sur ce casque ? Lu dans le composant des enchantements, sous
/// ses deux formes (avec ou sans `levels`).
fn a_respiration(stack: &ItemStack) -> bool {
    let Some(Tag::Compound(c)) = composant(stack, "minecraft:enchantments") else { return false };
    let cle = "minecraft:respiration".into();
    c.get(&cle).is_some()
        || matches!(c.get(&"levels".into()), Some(Tag::Compound(l)) if l.get(&cle).is_some())
}

// ---------------------------------------------------------------- toutes les 10 s

/// Plantes (mousse, azalée, baies lumineuses, fleur de spores) à 4 blocs au plus de la tête, lues
/// dans le monde quand la zone du joueur ne les a pas (revue F11).
fn plantes_du_monde(host: &dyn Host, level: LevelRef, tete: [i32; 3]) -> u32 {
    let r = regles::RAYON_PLANTES;
    let mut n = 0;
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let p = [tete[0] + dx, tete[1] + dy, tete[2] + dz];
                if let Some(i) = bloc_a(host, level, p)
                    && matches!(source_du_nom(nom_de_table(&i.nom), i.allume, i.bougies).souffle, regles::Souffle::Plante { .. })
                {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Au plus tant d'occupants comptés par zone, après le tri de ceux qui respirent.
const OCCUPANTS_MAX: usize = 64;
/// Au plus tant de fours étouffés gardés éteints par joueur.
const FOURS_MAX: usize = 32;

/// Ce que la zone demande au monde : plantes éclairées, occupants qui respirent, feux étouffés.
fn regarder_la_zone(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, dimension: &str) {
    let uuid = player.uuid();
    let Some(r) = jeu_thermique::releve_air(uuid, dimension) else { return };
    let lumiere = |p: [i32; 3]| {
        let dessus = [p[0], p[1] + 1, p[2]];
        [p, dessus]
            .iter()
            .flat_map(|q| [LightLayer::Block, LightLayer::Sky].map(|c| level.brightness(host, c, *q).unwrap_or(0)))
            .max()
            .unwrap_or(0)
    };
    let eclairees: Vec<[i32; 3]> =
        r.plantes.iter().copied().filter(|p| lumiere(*p) >= regles::LUMIERE_PLANTES).collect();
    let mut tetes = Vec::new();
    let mut trop = false;
    for e in level.entities_in(host, r.min, r.max).unwrap_or_default() {
        if host.living(e).is_none() {
            continue;
        }
        // Supports d'armure, morts-vivants et golems ne respirent pas (revue S6).
        let id = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
        if !regles::respire(&id) {
            continue;
        }
        // Un spectateur traverse la pièce sans y respirer (P5-C-m3).
        if &*id == "minecraft:player"
            && e.uuid(host).and_then(|u| host.player(u)).is_some_and(|p| p.is_spectator(host).unwrap_or(false))
        {
            continue;
        }
        let Some(p) = e.position(host) else { continue };
        let tete = [p[0].floor() as i32, (p[1] + 0.5).floor() as i32, p[2].floor() as i32];
        if jeu_thermique::piece_close(uuid, dimension, tete).is_none() {
            continue;
        }
        if tetes.len() >= OCCUPANTS_MAX {
            trop = true;
            break;
        }
        tetes.push(tete);
    }
    if trop {
        journal_une_fois(
            "occupants pleins",
            &format!("plus de {OCCUPANTS_MAX} créatures dans les pièces closes d'un joueur : les suivantes ne comptent pas pour l'air"),
        );
    }
    jeu_thermique::noter_air(uuid, dimension, &eclairees, &tetes);
    let mut eteints = 0;
    let mut etouffes = Vec::new();
    for pos in r.etouffes {
        match eteindre(host, level, pos) {
            Eteint::Four => {
                eteints += 1;
                if etouffes.len() < FOURS_MAX {
                    etouffes.push(pos);
                }
            }
            Eteint::Oui => eteints += 1,
            Eteint::Non => {}
        }
    }
    fours().insert(uuid, (level, etouffes));
    if eteints > 0 {
        dire(host, player, "feu_etouffe", vec![]);
    }
}

enum Eteint {
    Oui,
    Four,
    Non,
}

/// Éteint le feu en `pos` : `lit=false` pour un feu de camp, une bougie, une cheminée ou un poêle ;
/// une torche tombe ; un four perd son feu et sa cuisson.
fn eteindre(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Eteint {
    let Some(texte) = etat_texte(host, level, pos) else { return Eteint::Non };
    let nom = texte.split('[').next().unwrap_or_default();
    if matches!(nom, "minecraft:furnace" | "minecraft:smoker" | "minecraft:blast_furnace") {
        return if etouffer_four(host, level, pos) { Eteint::Four } else { Eteint::Non };
    }
    if texte.contains("lit=true") {
        return if poser(host, level, pos, &texte.replace("lit=true", "lit=false")) { Eteint::Oui } else { Eteint::Non };
    }
    if matches!(nom, "minecraft:torch" | "minecraft:wall_torch" | "minecraft:copper_torch" | "minecraft:copper_wall_torch")
        && matches!(level.destroy_block(host, pos, true, None, false), Ok(Some(_)))
    {
        return Eteint::Oui;
    }
    Eteint::Non
}

/// Un four sans air : son feu (emplacement 0 des données) et sa cuisson (emplacement 2) tombent à
/// zéro. Vrai s'il brûlait.
fn etouffer_four(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(be) = host.block_entity(level, pos) else { return false };
    let brulait = be.data_slots(host).is_some_and(|d| d.first().is_some_and(|v| *v > 0));
    let _ = be.set_data_slot(host, 0, 0);
    let _ = be.set_data_slot(host, 2, 0);
    brulait
}

/// Chaque seconde, les fours étouffés au dernier relevé restent éteints : ils ne rallument pas leur
/// combustible suivant pour finir une cuisson.
fn garder_les_fours_eteints(host: &mut dyn ServerHost, uuid: u128, level: LevelRef) {
    let liste = fours_a_garder(&fours(), uuid, level);
    for pos in liste {
        etouffer_four(host, level, pos);
    }
}

/// Les fours étouffés d'un joueur à garder éteints dans `level` : aucun s'il a changé de niveau
/// depuis le relevé (les positions sont celles d'un autre niveau, P5-C-M2).
fn fours_a_garder<L: PartialEq>(fours: &HashMap<u128, (L, Vec<[i32; 3]>)>, uuid: u128, level: L) -> Vec<[i32; 3]> {
    match fours.get(&uuid) {
        Some((l, liste)) if *l == level => liste.clone(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- bouteille et pompe

/// Accroupi, clic droit avec une bouteille d'air : on l'ouvre dans la pièce close. Vrai si l'objet
/// est une bouteille.
pub fn clic_objet(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, stack: &ItemStack, game_time: i64) -> bool {
    if stack.item().id(host) != BOUTEILLE {
        return false;
    }
    let entite = player.entity();
    if !entite.is_shift_key_down(host).unwrap_or(false) || player.is_spectator(host).unwrap_or(false) {
        return true;
    }
    if !accepte(&mut derniers_gestes(), player.uuid(), game_time, 10) {
        return true;
    }
    if !module_actif() {
        dire(host, player, "air_coupe", vec![]);
        return true;
    }
    // Une pile de bouteilles (`/give`) se viderait toute pour l'air d'une seule (P5-C-m2).
    if stack.count() != 1 {
        dire(host, player, "bouteille_une_a_la_fois", vec![]);
        return true;
    }
    let air = regles::SECONDES_BOUTEILLE.saturating_sub(stack.damage());
    if air == 0 {
        dire(host, player, "bouteille_vide", vec![]);
        return true;
    }
    let Some(position) = entite.position(host) else { return true };
    let (tete, _) = tete_et_pieds(position);
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    // Une pièce dont l'air est déjà bon gâcherait la bouteille (revue E10).
    if jeu_thermique::piece_close(player.uuid(), &dimension, tete).is_some_and(|(a, _)| a > regles::AIR_DEJA_BON) {
        dire(host, player, "bouteille_air_bon", vec![]);
        return true;
    }
    let part = air as f32 / regles::SECONDES_BOUTEILLE as f32;
    let tic = etat::game_time();
    match jeu_thermique::ouvrir_bouteille(player.uuid(), &dimension, tete, |v| regles::apport_bouteille(v, part), tic) {
        Some(volume) => {
            // En créatif, la bouteille reste pleine, comme les autres gestes (revue de la passe 5).
            if !player.is_creative(host).unwrap_or(false) {
                let mut vide = stack.clone();
                vide.set_damage(regles::SECONDES_BOUTEILLE);
                let _ = LivingRef::new(entite).set_hand_item(host, main, Some(vide));
            }
            son(host, player, "minecraft:block.fire.extinguish");
            let gain = regles::apport_bouteille(volume, part);
            dire(host, player, "bouteille_ouverte", vec![crate::jeu::format::nombre_texte(gain, 0), Text::literal(volume.to_string())]);
        }
        None => dire(host, player, "bouteille_dehors", vec![]),
    }
    true
}

fn est_pompe(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    bloc_a(host, level, pos).is_some_and(|i| &*i.nom == POMPE)
}

/// La pompe ne prend que l'air libre de la surface (revue F9) : monde normal, Y 0 ou plus, air du
/// lieu pur, hors d'une pièce close.
fn pompe_remplit_ici(host: &dyn Host, uuid: u128, level: LevelRef, dimension: &str, pos: [i32; 3]) -> bool {
    let dessus = [pos[0], pos[1] + 1, pos[2]];
    let biome = level.biome_at(host, dessus).unwrap_or_default();
    let monde = Monde::de_la_dimension(dimension);
    let lieu = regles::air_du_lieu(monde, &biome, dessus[1], 0);
    let close = jeu_thermique::piece_close(uuid, dimension, dessus).is_some();
    regles::pompe_remplit(monde, pos[1], lieu, close)
}

/// Côté client : le clic d'une bouteille sur la pompe s'arrête là (rien ne se pose).
pub fn clic_pompe_client(host: &dyn Host, level: LevelRef, pos: [i32; 3], stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| s.item().id(host) == BOUTEILLE) && est_pompe(host, level, pos)
}

/// Clic droit sur la pompe avec une bouteille : un coup de pompe, 12 s d'air (20 coups la
/// remplissent). Main vide : la pompe dit ce qu'il faut. Vrai si le clic s'arrête là.
pub fn clic_pompe(host: &mut dyn ServerHost, player: PlayerRef, main: Hand, pos: [i32; 3], stack: Option<&ItemStack>, game_time: i64) -> bool {
    let Some(level) = player.level(host) else { return false };
    if !est_pompe(host, level, pos) || player.is_spectator(host).unwrap_or(false) {
        return false;
    }
    let Some(s) = stack else {
        // Main droite vide : la pompe dit ce qu'il faut, si l'autre main est vide aussi ; sinon le
        // clic de la main gauche garde son tour (P5-C-m1).
        let nue = crate::jeu::bouilloire::main_nue(host, player, main, None);
        if nue && accepte(&mut derniers_gestes(), player.uuid(), game_time, 10) {
            dire(host, player, "pompe_tenir_bouteille", vec![]);
        }
        return nue;
    };
    if s.item().id(host) != BOUTEILLE {
        return false;
    }
    // Quatre coups par seconde au plus : un clic maintenu ne remplit pas une bouteille d'un coup.
    if !accepte(&mut derniers_gestes(), player.uuid(), game_time, 5) {
        return true;
    }
    if !module_actif() {
        dire(host, player, "air_coupe", vec![]);
        return true;
    }
    if s.count() != 1 {
        dire(host, player, "bouteille_une_a_la_fois", vec![]);
        return true;
    }
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    if !pompe_remplit_ici(host, player.uuid(), level, &dimension, pos) {
        dire(host, player, "pompe_air_vicie", vec![]);
        return true;
    }
    if s.damage() == 0 {
        dire(host, player, "bouteille_pleine", vec![]);
        return true;
    }
    let mut b = s.clone();
    b.set_damage(s.damage().saturating_sub(regles::secondes_par_coup()));
    let plein = pourcent_plein(&b);
    let _ = LivingRef::new(player.entity()).set_hand_item(host, main, Some(b));
    son(host, player, "minecraft:block.piston.contract");
    dire(host, player, "pompe_coup", vec![Text::literal(plein.to_string())]);
    true
}

fn pourcent_plein(b: &ItemStack) -> u32 {
    regles::SECONDES_BOUTEILLE.saturating_sub(b.damage()) * 100 / regles::SECONDES_BOUTEILLE
}

/// Une pompe alimentée par la redstone remplit en 10 s la bouteille tenue en main (l'une ou
/// l'autre, revue E16) près d'elle (à un bloc au plus des pieds ou de la tête).
fn remplir_a_la_pompe(host: &mut dyn ServerHost, player: PlayerRef, living: LivingRef, level: LevelRef, tete: [i32; 3], pieds: [i32; 3]) {
    let Some((main, b)) = [Hand::Main, Hand::Off].into_iter().find_map(|h| {
        living
            .hand_item(host, h)
            .filter(|b| b.item().id(host) == BOUTEILLE && b.damage() > 0 && b.count() == 1)
            .map(|b| (h, b))
    }) else {
        return;
    };
    let mut pompe = None;
    'cherche: for base in [pieds, tete] {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let p = [base[0] + dx, base[1] + dy, base[2] + dz];
                    if est_pompe(host, level, p) && level.has_neighbor_signal(host, p) {
                        pompe = Some(p);
                        break 'cherche;
                    }
                }
            }
        }
    }
    let Some(p) = pompe else { return };
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    if !pompe_remplit_ici(host, player.uuid(), level, &dimension, p) {
        return;
    }
    let par_seconde = regles::SECONDES_BOUTEILLE / regles::SECONDES_POMPE as u32;
    let mut n = b.clone();
    n.set_damage(b.damage().saturating_sub(par_seconde));
    let plein = pourcent_plein(&n);
    let _ = living.set_hand_item(host, main, Some(n));
    dire(host, player, "pompe_coup", vec![Text::literal(plein.to_string())]);
}

/// Le masque et la bouteille ne se réparent pas en en assemblant deux dans la grille (revues F7 et
/// S10) : le charbon se recharge par sa recette, l'air à la pompe.
pub struct NonReparable;

#[mod_api::horizon_part]
impl mod_api::ItemPart for NonReparable {
    fn is_combine_repairable(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::IsCombineRepairableEvent<'_>) {
        event.repairable = false;
    }
}

// ---------------------------------------------------------------- sommeil, /survie, oubli

/// Au réveil, après une nuit sautée : une nuit dans une pièce close à l'air vicié se paie (§8.4).
/// L'air est lu dans la zone du dormeur, celle qui a passé la nuit (revue S3).
pub fn reveil(host: &mut dyn ServerHost, uuid: u128) {
    if !module_actif() {
        return;
    }
    let Some(player) = host.player(uuid) else { return };
    // Le créatif et le spectateur ne respirent pas l'air du mod (comme à chaque seconde, P5-C-M2).
    if player.is_creative(host).unwrap_or(false) || player.is_spectator(host).unwrap_or(false) {
        return;
    }
    let entite = player.entity();
    let (Some(position), Some(living)) = (entite.position(host), host.living(entite)) else { return };
    let (tete, pieds) = tete_et_pieds(position);
    let dimension = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();
    let Some(air) = jeu_thermique::air_du_dormeur(uuid, &dimension, tete, pieds) else { return };
    let r = etat::reglages();
    const DEUX_MINUTES: i32 = 2 * 60 * 20;
    match regles::reveil(air, r.difficulte == Difficulte::Exigeante) {
        Reveil::Bon => {}
        Reveil::Mal => {
            effet_pour(host, living, "minecraft:nausea", 0, DEUX_MINUTES);
            effet_pour(host, living, "minecraft:weakness", 0, DEUX_MINUTES);
            // « 2 cœurs de moins », quelle que soit la difficulté (revue F15), sans tuer.
            let vie = living.health(host).unwrap_or(20.0);
            if vie > regles::DEGATS_REVEIL + 1.0 {
                blesser_sans_facteur(host, living, regles::DEGATS_REVEIL);
            } else if vie > 1.0 {
                let _ = living.set_health(host, 1.0);
            }
            dire(host, player, "reveil_fumee", vec![]);
        }
        Reveil::Grave { mortel: true } => {
            // Pas de message de réveil à un mort (revue E4) : l'écran de mort dit l'asphyxie.
            let vie = living.health(host).unwrap_or(20.0);
            blesser_sans_facteur(host, living, vie + 10.0);
        }
        Reveil::Grave { mortel: false } => {
            effet_pour(host, living, "minecraft:nausea", 0, DEUX_MINUTES);
            effet_pour(host, living, "minecraft:weakness", 1, DEUX_MINUTES);
            if living.health(host).unwrap_or(20.0) > 1.0 {
                let _ = living.set_health(host, 1.0);
            }
            dire(host, player, "reveil_asphyxie", vec![]);
        }
    }
}

/// La ligne de l'air pour `/survie`, traduite côté client.
pub fn ligne_survie(uuid: u128) -> Text {
    if !module_actif() {
        return message("cmd_air_coupe", vec![]);
    }
    let Some(s) = souffles().get(&uuid).copied() else {
        return message("cmd_air_inconnu", vec![]);
    };
    let lieu = message(if s.close { "cmd_air_lieu_piece" } else { "cmd_air_lieu_ici" }, vec![]);
    let suit = if (s.senti - s.respire).abs() >= 1.0 {
        message("cmd_air_corps_suit", vec![crate::jeu::format::nombre_texte(s.senti, 0)])
    } else {
        Text::literal("")
    };
    let stade = message(
        match s.stade {
            Stade::Bon => "cmd_air_stade_bon",
            Stade::Lourd => "cmd_air_stade_lourd",
            Stade::Vicie => "cmd_air_stade_vicie",
            Stade::Asphyxie => "cmd_air_stade_asphyxie",
            Stade::PlusDAir => "cmd_air_stade_plus_d_air",
        },
        vec![],
    );
    message(
        "cmd_air_ligne",
        vec![
            crate::jeu::format::nombre_texte(s.respire, 0),
            lieu,
            crate::jeu::format::nombre_texte(s.ici, 0),
            suit,
            stade,
        ],
    )
}

/// La clé de l'infobulle des objets de l'air. L'œil de l'Ender prévient de l'End (revue E2),
/// seulement quand le module est allumé.
pub fn infobulle(id: &str) -> Option<&'static str> {
    Some(match id {
        MASQUE => "filter_mask",
        SCAPHANDRE => "diving_helmet",
        BOUTEILLE => "air_tank",
        POMPE => "air_pump",
        "minecraft:ender_eye" if module_actif() => "ender_eye",
        _ => return None,
    })
}

/// Le joueur part ou réapparaît : sa respiration repart à neuf (le compteur du masque est dans le
/// masque).
pub fn oublier(uuid: u128) {
    souffles().remove(&uuid);
    derniers_gestes().remove(&uuid);
    fours().remove(&uuid);
}

/// Le monde se ferme.
pub fn oublier_le_monde() {
    souffles().clear();
    derniers_gestes().clear();
    fours().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    #[test]
    fn les_fours_etouffes_ne_valent_que_dans_leur_niveau() {
        // P5-C-M2 : le niveau tient lieu de `LevelRef`.
        let mut f = HashMap::new();
        f.insert(7u128, (1u8, vec![[0, 64, 0]]));
        assert_eq!(fours_a_garder(&f, 7, 1), vec![[0, 64, 0]]);
        assert!(fours_a_garder(&f, 7, 2).is_empty(), "passé dans un autre niveau");
        assert!(fours_a_garder(&f, 8, 1).is_empty());
    }

    /// Chaque message dit par l'air et les foyers a sa clé dans les deux langues (piège du lot B :
    /// pas de texte en dur, pas de clé oubliée).
    #[test]
    fn chaque_message_de_l_air_et_des_foyers_est_traduit() {
        let fr: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/fr_fr.json")).unwrap();
        let en: Value = mod_api::serde_json::from_str(include_str!("../../assets/realistic_survival/lang/en_us.json")).unwrap();
        let mut cles: Vec<String> = Vec::new();
        for source in [include_str!("air.rs"), include_str!("foyer.rs")] {
            for morceau in source.split("dire(host, player, ").skip(1) {
                // Le test lui-même cite le motif : seules les clés en minuscules comptent.
                if let Some(reste) = morceau.strip_prefix('"')
                    && let Some(c) = reste.split('"').next().filter(|c| c.chars().all(|x| x.is_ascii_lowercase() || x == '_'))
                {
                    cles.push(c.to_string());
                }
            }
        }
        for s in [Stade::Bon, Stade::Lourd, Stade::Vicie, Stade::Asphyxie, Stade::PlusDAir] {
            cles.extend(s.annonce().map(str::to_string));
            cles.push(s.flamme().to_string());
        }
        for c in [Cause::Fumee, Cause::Soufre, Cause::Oxygene, Cause::Vide] {
            cles.push(c.conseil().to_string());
        }
        cles.extend(
            ["foyer_eteint_charge", "foyer_allume_sans_conduit", "foyer_sans_piece", "foyer_bois_du_nether", "foyer_trop_petit"]
                .map(str::to_string),
        );
        assert!(cles.len() > 25, "{cles:?}");
        for c in cles {
            let cle = format!("message.realistic_survival.{c}");
            assert!(fr[&cle].is_string() && en[&cle].is_string(), "{cle}");
        }
        for cle in ["death.attack.realistic_survival.asphyxie", "infobulle.realistic_survival.ender_eye"] {
            assert!(fr[cle].is_string() && en[cle].is_string(), "{cle}");
        }
    }

    #[test]
    fn tete_et_pieds_d_une_position() {
        assert_eq!(tete_et_pieds([0.5, 64.0, -0.5]), ([0, 65, -1], [0, 64, -1]));
    }

    /// Les durées des objets dans les fichiers produits par le générateur sont celles du code (F10).
    #[test]
    fn les_objets_de_l_air_ont_les_durees_du_code() {
        let bouteille: Value = mod_api::serde_json::from_str(include_str!("../../data/realistic_survival/horizon/item/air_tank.json")).unwrap();
        let masque: Value = mod_api::serde_json::from_str(include_str!("../../data/realistic_survival/horizon/item/filter_mask.json")).unwrap();
        let usure = |v: &Value| v.pointer("/components/minecraft:max_damage").and_then(Value::as_u64);
        assert_eq!(usure(&bouteille), Some(regles::SECONDES_BOUTEILLE as u64));
        assert_eq!(usure(&masque), Some(regles::USURE_MASQUE as u64));
        // La bouteille sort vide de l'établi (F7).
        let recette: Value = mod_api::serde_json::from_str(include_str!("../../data/realistic_survival/recipe/air_tank.json")).unwrap();
        assert_eq!(
            recette.pointer("/result/components/minecraft:damage").and_then(Value::as_u64),
            Some(regles::SECONDES_BOUTEILLE as u64)
        );
    }

    #[test]
    fn la_ligne_survie_de_l_air_se_traduit_en_fr_et_en() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let u = 0xA1B2_C3D4_0001_u128;
        souffles().insert(
            u,
            Souffle {
                respire: 42.0,
                ici: 38.0,
                senti: 55.0,
                close: true,
                stade: Stade::Vicie,
                ..Souffle::default()
            },
        );
        let ligne = ligne_survie(u);
        oublier(u);
        assert_eq!(
            rendre(&ligne, &fr),
            "Air respiré 42\u{a0}% · pièce close 38\u{a0}% · le corps suit (55\u{a0}%) · vicié"
        );
        assert_eq!(
            rendre(&ligne, &en),
            "Air breathed 42% · closed room 38% · body adjusting (55%) · foul"
        );
    }
}
