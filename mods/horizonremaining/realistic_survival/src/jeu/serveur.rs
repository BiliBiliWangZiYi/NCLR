//! Boucles du serveur : le joueur chaque seconde, le monde chaque jour, les bêtes, les cultures.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::{
    ActiveEffect, AttachmentType, Holder, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost,
    Text,
};

use crate::domaine::abri::{detecter, temperature_interieure};
use crate::domaine::climat::{self, Environnement, Exposition, chaleur_sources};
use crate::domaine::corps::{self, Activite, EtatCorps, Sechage};
use crate::domaine::elevage;
use crate::domaine::hydratation::{self, Besoins, Boisson};
use crate::domaine::maladie::{self, Provenance, SEUIL_MANQUE, Stade, Symptomes};
use crate::domaine::meteo::{self, Hasard};
use crate::domaine::nutrition;
use crate::domaine::reglages::{Difficulte, ModeleHabitat, Reglages};
use crate::domaine::saisons::{Date, Saison, date, date_effective};
use crate::domaine::thermique::conditions_du_lieu;
use crate::domaine::vetements::bilan;
use crate::jeu::eau;
use crate::jeu::gourde;
use crate::jeu::etat::{self, BETE, CALENDRIER, ContexteMonde, EtatJoueur, JOUEUR, PARTAGE};
use crate::jeu::lecture;
use crate::jeu::thermique as jeu_thermique;

/// Durée des effets posés chaque seconde : un peu plus de deux secondes, pour qu'ils tiennent entre
/// deux calculs. L'icône est cachée (elle clignoterait sous 10 s) : le HUD et la barre d'action
/// disent la cause.
const DUREE_EFFET: i32 = 50;

/// Joueurs dont la régénération naturelle est coupée (soif ou maladie) : numéro d'entité (ce que
/// le hook de soin connaît) et UUID (ce que la déconnexion connaît).
static REGENERATION_COUPEE: LazyLock<Mutex<HashMap<u32, u128>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn regeneration_coupee() -> std::sync::MutexGuard<'static, HashMap<u32, u128>> {
    etat::verrou(&REGENERATION_COUPEE)
}

/// Vrai si ce soin doit être refusé : la régénération naturelle (un point de vie au plus à la fois)
/// d'un joueur assoiffé ou malade. Un joueur sous l'effet Régénération (potion, pomme dorée) n'est
/// pas dans la table : ses soins passent ; la Santé instantanée, plus forte, passe toujours.
pub fn soin_refuse(entite: u32, montant: f32) -> bool {
    if montant > 1.0 {
        return false;
    }
    if regeneration_coupee().contains_key(&entite) {
        return true;
    }
    // Air lourd ou vicié : un soin naturel sur deux est refusé, compté soin par soin et non à
    // l'horloge (revue F6 : le jeu soigne toutes les 4 s, toujours à la même parité).
    match etat::verrou(&REGENERATION_RALENTIE).get_mut(&entite) {
        Some((_, refuse)) => {
            *refuse = !*refuse;
            *refuse
        }
        None => false,
    }
}

/// Joueurs dont la régénération naturelle est ralentie (air), et l'alternance de leurs soins.
static REGENERATION_RALENTIE: LazyLock<Mutex<HashMap<u32, (u128, bool)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn ralentir_regeneration(entite: u32, uuid: u128, ralentie: bool) {
    let mut t = etat::verrou(&REGENERATION_RALENTIE);
    t.retain(|e, (u, _)| *u != uuid || *e == entite);
    if ralentie {
        t.entry(entite).or_insert((uuid, false));
    } else {
        t.remove(&entite);
    }
}

pub(crate) fn couper_regeneration(entite: u32, uuid: u128, coupee: bool) {
    let mut t = regeneration_coupee();
    // Un joueur mort ou passé dans une autre dimension change de numéro d'entité : l'ancien numéro
    // part, sans quoi il couperait les soins de l'entité qui le reprendrait (G-C4).
    t.retain(|e, u| *u != uuid || *e == entite);
    if coupee {
        t.insert(entite, uuid);
    } else {
        t.remove(&entite);
    }
}

/// Un joueur part : on l'oublie par son UUID (il n'est déjà plus en ligne).
pub fn depart(uuid: u128) {
    regeneration_coupee().retain(|_, u| *u != uuid);
    etat::verrou(&REGENERATION_RALENTIE).retain(|_, (u, _)| *u != uuid);
    etat::verrou(&ARRIVEES).remove(&uuid);
    etat::verrou(&AUBES).remove(&uuid);
}

/// Les aubes attendues dehors chez un joueur (revue E5) : la prochaine, avec la météo du jour ou
/// du lendemain, et celle du cœur de l'hiver, sans vague. Pour `/survie meteo`, le conseil des
/// longues nuits et l'annonce de l'hiver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aubes {
    pub cette_nuit: f32,
    pub hiver: f32,
}

static AUBES: LazyLock<Mutex<HashMap<u128, Aubes>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Les aubes connues d'un joueur de l'Overworld.
pub fn aubes_du_joueur(uuid: u128) -> Option<Aubes> {
    etat::verrou(&AUBES).get(&uuid).copied()
}

/// Le jour du monde du cœur de l'hiver de l'année de `d`.
fn coeur_de_l_hiver(d: &Date) -> i64 {
    let jps = d.jours_par_saison.clamp(1, 10_000) as i64;
    d.jour - d.jour.rem_euclid(4 * jps) + 3 * jps + jps / 2
}

/// Calcule les aubes d'un lieu (`climat::aube`, la seule règle) : la prochaine aube est celle de
/// demain passé 5 h.
fn aubes_du_lieu(env: &Environnement, d: &Date, heure: f32, aujourd_hui: &meteo::MeteoJour, demain: &meteo::MeteoJour, r: &Reglages) -> Aubes {
    let date_du = |jour: i64| crate::domaine::saisons::date_effective(jour, 0.2, d.jours_par_saison, r.modules.saisons);
    let (jour, meteo_aube) = if heure < climat::HEURE_AUBE { (d.jour, aujourd_hui) } else { (d.jour.saturating_add(1), demain) };
    Aubes {
        cette_nuit: climat::aube(env, &date_du(jour), meteo_aube, r),
        hiver: climat::aube(env, &date_du(coeur_de_l_hiver(d)), &meteo::MeteoJour::default(), r),
    }
}

/// L'hiver s'annonce trois jours avant et à son premier jour, là où ses aubes gèlent (sous 5 °C).
const AUBE_D_ANNONCE: f32 = 5.0;

/// La clé de l'annonce de l'hiver de ce jour, s'il y en a une (revue E5).
pub fn annonce_de_l_hiver(d: &Date, aube_hiver: f32, saisons: bool) -> Option<&'static str> {
    let jps = d.jours_par_saison.clamp(1, 10_000) as i64;
    if !saisons || aube_hiver.is_nan() || aube_hiver >= AUBE_D_ANNONCE {
        return None;
    }
    let jour_annee = d.jour.rem_euclid(4 * jps);
    if jour_annee == 3 * jps {
        Some("hiver_arrive")
    } else if jps >= 4 && jour_annee == 3 * jps - 3 {
        Some("hiver_bientot")
    } else {
        None
    }
}

/// Retient les aubes du joueur, et lui annonce l'hiver le jour venu, une fois par jour.
#[allow(clippy::too_many_arguments)]
fn noter_les_aubes(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    e: &mut etat::EtatJoueur,
    env: &Environnement,
    d: &Date,
    heure: f32,
    aujourd_hui: &meteo::MeteoJour,
    r: &Reglages,
) {
    let a = aubes_du_lieu(env, d, heure, aujourd_hui, &etat::monde().meteo_demain, r);
    etat::verrou(&AUBES).insert(player.uuid(), a);
    if e.annonce_hiver == d.jour {
        return;
    }
    let Some(cle) = annonce_de_l_hiver(d, a.hiver, r.modules.saisons) else {
        return;
    };
    let texte = crate::jeu::eau::message(cle, vec![crate::jeu::format::nombre_texte(a.hiver, 0)]);
    if player.tell(host, texte) == Ok(true) {
        e.annonce_hiver = d.jour;
    }
}

/// Tics d'attente après l'arrivée d'un joueur (5 s) : le serveur lui envoie alors ses chunks, et la
/// connexion n'a plus de place. Pendant ce temps, le mod n'écrit rien dans son état synchronisé et
/// ne pose rien au sol autour de lui. Une synchronisation refusée (« Backpressure ») laisse non
/// envoyés tous les autres changements du joueur, et la connexion s'est coupée dans la même
/// seconde (essais du 14/12 et du 16/12/2026).
pub const ATTENTE_D_ARRIVEE: u32 = 100;

/// Les joueurs arrivés depuis peu et le nombre de tics qu'il leur reste à attendre.
static ARRIVEES: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Un joueur se connecte : son attente commence.
pub fn arrivee(uuid: u128) {
    etat::verrou(&ARRIVEES).insert(uuid, ATTENTE_D_ARRIVEE);
}

/// Un tic du joueur : son attente avance d'un tic, et finit à zéro.
fn avancer_l_arrivee(uuid: u128) {
    let mut a = etat::verrou(&ARRIVEES);
    if let Some(reste) = a.get_mut(&uuid) {
        *reste = reste.saturating_sub(1);
        if *reste == 0 {
            a.remove(&uuid);
        }
    }
}

/// Le joueur est-il encore dans son attente d'arrivée ? Un joueur déjà connecté au chargement du
/// mod n'en a pas.
pub fn en_arrivee(uuid: u128) -> bool {
    etat::verrou(&ARRIVEES).contains_key(&uuid)
}

/// Graine secrète tirée au démarrage, jamais envoyée au client : sans elle, un client qui connaît le
/// temps de jeu et son UUID saurait à quel tick boire sans tomber malade.
static SECRET: LazyLock<u64> = LazyLock::new(|| {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(0x5eed);
    h.finish()
});

/// Erreurs déjà écrites dans le journal : une fois par type de pièce jointe, pas à chaque seconde.
static ERREURS_DITES: LazyLock<Mutex<HashSet<(&'static str, &'static str)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub(crate) fn journal_une_fois(cle: &'static str, texte: &str) {
    journal_une_fois_par(cle, "", texte);
}

/// Une clé par geste : une erreur de lecture ne cache pas une erreur d'écriture (G-C8).
fn journal_une_fois_par(cle: &'static str, geste: &'static str, texte: &str) {
    let nouveau = etat::verrou(&ERREURS_DITES).insert((cle, geste));
    if nouveau {
        journal(&format!("{texte} (signalé une seule fois)"));
    }
}

/// Écrit une ligne au journal du jeu. Jamais `eprintln!` : il panique quand la sortie d'erreur
/// est fermée, et la panique dans un hook fait planter le jeu (essai du 14/12/2026 : le lanceur
/// qui avait ouvert le jeu s'était arrêté, le tic du niveau a planté le serveur).
pub fn journal(texte: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "[realistic_survival] {texte}");
}

/// Lit une pièce jointe ; une erreur saute le calcul et s'écrit une fois.
pub fn lire<T: Clone + Send + Sync + 'static>(
    host: &mut dyn ServerHost,
    t: &AttachmentType<T>,
    holder: Holder,
) -> Option<T> {
    match t.get(host.attachments(), holder) {
        Ok(v) => Some(v),
        Err(e) => {
            journal_une_fois_par(t.name, "lecture", &format!("lecture de {} impossible : {e:?}", t.name));
            None
        }
    }
}

pub fn ecrire<T: Clone + Send + Sync + 'static>(
    host: &mut dyn ServerHost,
    t: &AttachmentType<T>,
    holder: Holder,
    v: T,
) {
    if let Err(e) = t.set(host.attachments(), holder, v) {
        journal_une_fois_par(t.name, "écriture", &format!("écriture de {} impossible : {e:?}", t.name));
    }
}

/// Écrit une pièce jointe seulement si sa forme enregistrée change. Une pièce `sync: true` part au
/// client à chaque `set`, même identique. La comparaison porte sur la forme encodée, où les nombres
/// sont comparés bit à bit : un `NaN` (air intérieur absent) égal à lui-même ne réécrit rien. Sans
/// codec, sans valeur déjà là ou sur une erreur d'encodage, la pièce s'écrit.
pub fn ecrire_si_change<T: Clone + Send + Sync + 'static>(
    host: &mut dyn ServerHost,
    t: &AttachmentType<T>,
    holder: Holder,
    v: T,
) {
    if let Some(codec) = &t.codec
        && let Ok(Some(avant)) = t.get_existing(host.attachments(), holder)
        && meme_forme(codec, &avant, &v)
    {
        return;
    }
    ecrire(host, t, holder, v);
}

/// Deux valeurs ont-elles la même forme encodée ? Une erreur d'encodage compte comme un changement.
fn meme_forme<T>(codec: &mod_api::AttachmentCodec<T>, a: &T, b: &T) -> bool {
    matches!(((codec.encode)(a), (codec.encode)(b)), (Ok(x), Ok(y)) if x == y)
}

/// Date retenue par les règles et météo du jour, d'après le contexte du monde.
pub fn date_et_meteo(m: &ContexteMonde, r: &Reglages) -> (Date, meteo::MeteoJour) {
    let d = date_effective(
        m.jour(),
        m.fraction_jour(),
        r.jours_par_saison,
        r.modules.saisons,
    );
    let meteo = if r.modules.meteo {
        m.meteo
    } else {
        meteo::MeteoJour::default()
    };
    (d, meteo)
}

/// Le modificateur de dégâts du manque de protéines, posé, changé ou retiré selon le malus.
pub fn force_reduite(host: &mut dyn ServerHost, living: LivingRef, malus: u8) {
    let Ok(id) = mod_api::Identifier::from_parts(crate::MOD_ID, "manque_de_proteines") else {
        return;
    };
    if malus == 0 {
        let _ = living.remove_attribute_modifier(host, "minecraft:attack_damage", &id);
        return;
    }
    let m = mod_api::AttributeModifier::new(id, -0.1 * malus as f64, mod_api::AttributeOperation::AddMultipliedTotal);
    let _ = living.replace_attribute_modifier(host, "minecraft:attack_damage", m, mod_api::ModifierLifetime::Transient);
}

pub(crate) fn effet(host: &mut dyn ServerHost, living: LivingRef, id: &str, amplificateur: i32) {
    effet_pour(host, living, id, amplificateur, DUREE_EFFET);
}

/// Un effet qui montre son icône (effets de l'air, revue E7) pour `duree` tics.
pub(crate) fn effet_visible(host: &mut dyn ServerHost, living: LivingRef, id: &str, amplificateur: i32, duree: i32) {
    if let Some(cle) = host.effect_key(id) {
        let e = ActiveEffect::new(cle, duree, amplificateur, true, false, true);
        living.add_effect(host, &e);
    }
}

/// Un effet pour `duree` tics (le réveil dans une pièce enfumée dure deux minutes).
pub(crate) fn effet_pour(host: &mut dyn ServerHost, living: LivingRef, id: &str, amplificateur: i32, duree: i32) {
    if let Some(cle) = host.effect_key(id) {
        let e = ActiveEffect::new(cle, duree, amplificateur, true, false, false);
        living.add_effect(host, &e);
    }
}

/// Vrai si le type de dégât est enregistré dans le registre vivant du monde (permet de distinguer
/// un pack de données absent d'un coup refusé par invulnérabilité ou un autre mod, V-M1).
pub(crate) fn type_degats_existe(host: &dyn ServerHost, type_degats: &str) -> bool {
    host.registry_entry("minecraft:damage_type", type_degats).is_some()
}

/// Des dégâts du mod. Retourne vrai si le coup a été accepté par le jeu.
pub(crate) fn degats(
    host: &mut dyn ServerHost,
    living: LivingRef,
    type_degats: &str,
    montant: f32,
    r: &Reglages,
) -> bool {
    let montant = montant * r.difficulte.facteur();
    // En difficulté accessible, la soif et le climat ne tuent pas : on s'arrête à un demi-cœur.
    if r.difficulte == Difficulte::Accessible {
        let vie = living.health(host).unwrap_or(20.0);
        if vie - montant < 1.0 {
            return true;
        }
    }
    living.entity().hurt(host, type_degats, montant, None, None) == Some(true)
}

// ---------------------------------------------------------------- monde

/// Le climat de la partie au dernier chargement des réglages (coefficients des saisons, du jour et de
/// la nuit), et le changement qui reste à annoncer aux opérateurs (revue S2, E7).
#[allow(clippy::type_complexity)]
static CLIMAT: Mutex<(Option<(f32, f32)>, Option<((f32, f32), (f32, f32))>)> = Mutex::new((None, None));

/// Les coefficients en texte : « 1,2 », ou « 1,2 / 1,4 » (saisons / jour et nuit).
fn texte_du_climat((saisons, jour): (f32, f32)) -> String {
    use crate::jeu::commandes::fois;
    if saisons == jour { fois(saisons) } else { format!("{} / {}", fois(saisons), fois(jour)) }
}

/// À chaque chargement des réglages : le climat de la partie et son origine au journal du serveur ;
/// un changement est aussi annoncé aux opérateurs au tic suivant (`annoncer_le_climat`). Il vaut
/// tout de suite, sans transition, mondes existants compris (choix de Claude du 16/12/2026, à
/// valider par Kolann).
pub fn noter_le_climat(r: &Reglages) {
    let k = r.amplitudes_climat();
    let origine = match r.origine_climat() {
        Some(Difficulte::Accessible) => "difficulte = accessible",
        Some(Difficulte::Moderee) => "difficulte = moderee",
        Some(Difficulte::Exigeante) => "difficulte = exigeante",
        None => "réglage [climat]",
    };
    journal(&format!(
        "climat de la partie : écarts des saisons x{}, du jour et de la nuit x{} ({origine})",
        crate::jeu::commandes::fois(k.0),
        crate::jeu::commandes::fois(k.1)
    ));
    // Les plages des bêtes ne valent que jusqu'à ×1,4 (revue S7).
    if r.au_dela_des_plages_des_betes() {
        journal(&format!(
            "attention : écarts des saisons au-delà de x{} ; les plages de survie des bêtes n'y sont pas calées, \
             des bêtes peuvent mourir dans leur biome de naissance",
            crate::jeu::commandes::fois(crate::domaine::reglages::AMPLITUDE_PLAGES_BETES)
        ));
    }
    if r.hiver_tempere_doux {
        journal("climat : hiver tempéré doux (-7 °C au cœur de l'hiver autour de la moyenne)");
    }
    let mut c = etat::verrou(&CLIMAT);
    if let Some(avant) = c.0
        && avant != k
    {
        journal(&format!("climat : écarts x{} -> x{}, sans transition", texte_du_climat(avant), texte_du_climat(k)));
        c.1 = Some((avant, k));
    }
    c.0 = Some(k);
}

/// Les coefficients pour un message traduit (revue E12) : « 1,2 » ou « 1,2 / 1,4 », le séparateur
/// décimal de la langue du joueur. `texte_du_climat` reste pour le journal, en français.
fn climat_traduit((s, j): (f32, f32)) -> Text {
    if s == j {
        crate::jeu::format::nombre_texte(s, 1)
    } else {
        crate::jeu::format::nombre_texte(s, 1)
            .append(Text::literal(" / "))
            .append(crate::jeu::format::nombre_texte(j, 1))
    }
}

/// Annonce aux opérateurs connectés un changement du climat de la partie (« Climat : écarts ×1,2 →
/// ×1,4 »), une fois.
fn annoncer_le_climat(host: &mut dyn ServerHost, level: LevelRef) {
    let Some((avant, apres)) = etat::verrou(&CLIMAT).1.take() else {
        return;
    };
    let r = etat::reglages();
    let origine = eau::message(crate::jeu::commandes::origine_du_climat(&r), vec![]);
    let texte = eau::message("climat_change", vec![climat_traduit(avant), climat_traduit(apres), origine]);
    for joueur in level.online_players(host).unwrap_or_default() {
        if joueur.permission_level(host).unwrap_or(0) >= 2 {
            let _ = joueur.tell(host, texte.clone());
        }
    }
}

/// La veille de la mousson, les joueurs qui sont sous les tropiques l'apprennent (revue E5) : « La
/// mousson commence demain : pluie de 12 h à 22 h, orage de 16 h à 19 h. »
fn annoncer_la_mousson(host: &mut dyn ServerHost, level: LevelRef) {
    let (cle, args) = meteo::annonce_mousson_demain();
    let texte = eau::message(cle, args.into_iter().map(Text::literal).collect());
    for joueur in level.online_players(host).unwrap_or_default() {
        let sous_les_tropiques = lire(host, &JOUEUR, Holder::Player(joueur.uuid()))
            .is_some_and(|e| e.tropiques & etat::TROPIQUES_ACTIFS != 0);
        if sous_les_tropiques {
            let _ = joueur.tell(host, texte.clone());
        }
    }
}

/// Chaque tick du niveau principal : tient le contexte à jour, tire la météo à chaque nouveau jour.
pub fn tick_niveau(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(principal) = host.level("minecraft:overworld") else {
        return;
    };
    if principal != level {
        return;
    }
    annoncer_le_climat(host, level);
    let Some(game_time) = level.game_time(host) else {
        return;
    };
    etat::GAME_TIME.store(game_time, std::sync::atomic::Ordering::Relaxed);
    let day_time = level.day_time(host).unwrap_or(0);
    let mut m = etat::monde();
    m.game_time = game_time;
    m.day_time = day_time;
    if let Some(decalage) = m.decalage_en_attente.take() {
        // Ici, `Holder::Level` est l'Overworld : le calendrier y est gardé (G-F4).
        ecrire(
            host,
            &CALENDRIER,
            Holder::Level,
            etat::Calendrier {
                decalage_jours: decalage,
            },
        );
    } else if !m.pret || game_time % 100 == 0 {
        m.graine = level.seed(host).unwrap_or(0) as u64;
        m.decalage_jours = lire(host, &CALENDRIER, Holder::Level)
            .map(|c| c.decalage_jours)
            .unwrap_or(0);
    }
    m.pret = true;
    let r = etat::reglages();
    m.caler_ciel(&r);
    let jour = m.jour();
    if r.modules.elevage && m.elevage_depuis.is_none() {
        m.elevage_depuis = allumer_l_elevage(host, level, jour);
    }
    if jour != m.jour_meteo {
        let aujourd_hui = date(jour, 0.0, r.jours_par_saison);
        let demain = date(jour.saturating_add(1), 0.0, r.jours_par_saison);
        let apres = date(jour.saturating_add(2), 0.0, r.jours_par_saison);
        // La météo tirée est commune à tout le monde ; sous les tropiques, la pluie suit les heures
        // (`meteo::pleut_ici`), et le jeu, qui n'a qu'une météo, garde celle-ci.
        m.meteo = meteo::du_jour(m.graine, &aujourd_hui, &demain);
        m.meteo_demain = meteo::du_jour(m.graine, &demain, &apres);
        m.jour_meteo = jour;
        if r.modules.meteo {
            // Jusqu'au prochain lever, en tics réels : le temps du jeu se compte à la vitesse 1.
            let reel = m.ciel_du_jour().reel_depuis_lever(day_time);
            let reste = (24_000.0 - reel).clamp(0.0, 24_000.0) as i32 + 20;
            let pleut = m.meteo.ciel.pleut();
            let orage = m.meteo.ciel == meteo::Ciel::Orage;
            let (clair, temps) = if pleut { (0, reste) } else { (reste, 0) };
            level.set_weather(host, clair, temps, pleut, orage);
        }
        journal(&format!(
            "jour {} : {} ({}), vent {:.0} km/h{}",
            jour + 1,
            aujourd_hui.libelle(),
            m.meteo.ciel.nom(),
            m.meteo.vent_moyen,
            if m.meteo.vague != 0.0 {
                format!(", vague {:+.0} °C", m.meteo.vague)
            } else {
                String::new()
            }
        ));
        if r.modules.meteo && r.modules.saisons && meteo::mousson_demain(&aujourd_hui, &demain) {
            annoncer_la_mousson(host, level);
        }
    }
    {
        let mut g = etat::verrou(&PARTAGE.monde);
        *g = m;
    }
}

/// Le jour où le stress des bêtes s'est allumé, relu sur le niveau principal ; la première fois, il
/// est noté et les joueurs sont prévenus des trois jours de grâce (A2 du lot E). `None` si la pièce
/// jointe ne se lit pas : on réessaie au tic suivant, sans rien écrire.
fn allumer_l_elevage(host: &mut dyn ServerHost, level: LevelRef, jour: i64) -> Option<i64> {
    let e = etat::ELEVAGE.get(host.attachments(), Holder::Level).ok()?;
    if let Some(d) = e.depuis {
        return Some(d);
    }
    ecrire(host, &etat::ELEVAGE, Holder::Level, etat::Elevage { depuis: Some(jour) });
    for p in level.online_players(host).unwrap_or_default() {
        let cle = crate::jeu::reserves::accorde("elevage_grace", elevage::GRACE_JOURS);
        crate::jeu::eau::ecrire(host, p, &cle, vec![Text::literal(elevage::GRACE_JOURS.to_string())]);
    }
    Some(jour)
}

/// Le stress des bêtes compte-t-il déjà ? Pas pendant les trois jours de grâce (A2 du lot E).
pub fn elevage_en_grace() -> bool {
    let m = etat::monde();
    m.elevage_depuis.is_none_or(|d| elevage::en_grace(d, m.jour()))
}

/// À la connexion, pendant la grâce : le joueur apprend que ses bêtes vont compter (A2).
pub fn prevenir_de_la_grace(host: &mut dyn ServerHost, player: PlayerRef) {
    let m = etat::monde();
    if !etat::reglages().modules.elevage {
        return;
    }
    if let Some(d) = m.elevage_depuis
        && elevage::en_grace(d, m.jour())
    {
        let reste = (d + elevage::GRACE_JOURS - m.jour()).max(1);
        let cle = crate::jeu::reserves::accorde("elevage_grace", reste);
        crate::jeu::eau::ecrire(host, player, &cle, vec![Text::literal(reste.to_string())]);
    }
}

// ---------------------------------------------------------------- joueur

/// Chaque tick : ce qui doit tenir d'un tick à l'autre (givre, sprint interdit), et l'attente
/// d'arrivée qui avance.
pub fn maintenir(host: &mut dyn ServerHost, player: PlayerRef) {
    avancer_l_arrivee(player.uuid());
    let mem = etat::memoire(player.uuid());
    let entite = player.entity();
    if mem.givre > 0 {
        let actuel = entite.ticks_frozen(host).unwrap_or(0);
        if actuel < mem.givre {
            entite.set_ticks_frozen(host, mem.givre);
        }
    }
    if mem.sprint_interdit
        && entite.is_sprinting(host).unwrap_or(false)
        && let Some(l) = host.living(entite)
    {
        l.set_sprinting(host, false);
    }
}

/// Le joueur a cassé un bloc : compte comme minage au prochain calcul.
pub fn a_mine(uuid: u128) {
    etat::modifier_memoire(uuid, |m| m.minage = true);
}

/// Calcul du corps sauté (spectateur, modules du corps coupés) : le client reçoit quand même le
/// calendrier, sinon les couleurs des saisons, la lumière et l'écran restent figés au dernier jour
/// envoyé (captures des saisons en spectateur du 15/12/2026). La famille de climat et « sous terre »
/// gardent leur dernière valeur : il faudrait relire l'environnement, ce que ce chemin évite.
/// Rien n'est écrit pour un joueur encore sans état, ni par-dessus un état d'une version plus
/// récente du mod (revue cyber C1, C2).
/// L'état d'un joueur, ou un état neuf s'il n'en a pas encore : un joueur arrivé en spectateur, ou
/// sur un monde aux modules du corps coupés, reçoit quand même le calendrier et le ciel, sans quoi
/// son client attend toujours (contre-revue passe 5, P4-M1). Une lecture en erreur ne rend rien.
fn etat_ou_neuf(host: &mut dyn ServerHost, holder: Holder) -> Option<EtatJoueur> {
    match JOUEUR.get_existing(host.attachments(), holder) {
        Ok(Some(e)) => Some(e),
        Ok(None) => Some(EtatJoueur::default()),
        Err(_) => None,
    }
}

fn envoyer_calendrier(host: &mut dyn ServerHost, player: PlayerRef, r: &Reglages) {
    let uuid = player.uuid();
    let holder = Holder::Player(uuid);
    let store = host.attachments();
    // `saved` ne rend la forme enregistrée que tant qu'elle n'est pas décodée : un état déjà décodé
    // est du format du mod.
    match store.saved(holder, JOUEUR.namespace, JOUEUR.name) {
        Ok(Some(c)) if etat::format_joueur_inconnu(&c) => return,
        Ok(_) => {}
        Err(_) => return,
    }
    let Some(mut e) = etat_ou_neuf(host, holder) else {
        return;
    };
    let m = etat::monde();
    let (_, meteo_jour) = date_et_meteo(&m, r);
    let y = player.entity().position(host).map(|p| p[1]);
    let vent = match y {
        Some(y) if r.modules.meteo => meteo::vent(&meteo_jour, m.fraction_jour(), y),
        Some(_) => 0.0,
        None => e.vent,
    };
    // La famille de climat garde sa dernière valeur (voir plus haut) : le ciel du lieu la suit, à
    // l'heure d'horloge (revue E1).
    let horloge = m.ciel_du_jour().heure_horloge(m.day_time);
    let (d, _) = date_et_meteo(&m, r);
    // `e.famille` est celle du lieu (`climat::famille_du_lieu` : une rivière de jungle est tropicale).
    let vue = meteo_vue(&meteo_jour, etat::famille_depuis(e.famille), &d, horloge, r);
    if caler_calendrier(&mut e, &m, &vue, vent) {
        ecrire_si_change(host, &JOUEUR, holder, e);
    }
}

/// La météo du jour vue d'un lieu : son ciel est celui du lieu (`meteo::ciel_ici` ; sous les
/// tropiques, celui de l'heure d'horloge `horloge`). Le HUD, la lumière et les sons du client le
/// lisent.
fn meteo_vue(meteo_jour: &meteo::MeteoJour, famille: crate::domaine::saisons::Famille, d: &Date, horloge: f32, r: &Reglages) -> meteo::MeteoJour {
    meteo::MeteoJour { ciel: meteo::ciel_ici(famille, d, horloge, meteo_jour.ciel, r), ..*meteo_jour }
}

/// Met dans l'état envoyé au client le jour, le ciel, le vent, la vague et le réglage du ciel du
/// jour (D5 du lot « jour ») ; seul endroit qui les écrit (revue F2). Rend `true` si quelque chose a
/// changé.
fn caler_calendrier(e: &mut etat::EtatJoueur, m: &ContexteMonde, meteo_jour: &meteo::MeteoJour, vent: f32) -> bool {
    let cle = |e: &etat::EtatJoueur| {
        (e.jour, e.ciel, e.vent.to_bits(), e.vague.to_bits(), e.jour_actif, e.amplitude_jour, e.jours_par_saison, e.decalage)
    };
    let avant = cle(e);
    e.jour = m.jour();
    e.ciel = meteo_jour.ciel.code();
    e.vent = vent;
    e.vague = meteo_jour.vague;
    let reglage = m.reglage_ciel;
    e.jour_actif = reglage.actif;
    e.amplitude_jour = (reglage.amplitude.clamp(0.0, 1.0) * 100.0).round() as u8;
    e.jours_par_saison = reglage.jours_par_saison;
    e.decalage = m.decalage_jours;
    cle(e) != avant
}

/// L'air du lieu : le climat de la colonne (retenu, ou relu si `relire` ou s'il n'est pas connu),
/// l'environnement à la tête et l'air du mod. `None` si le climat ne se lit pas.
#[allow(clippy::too_many_arguments)]
fn air_du_lieu(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    pieds: [i32; 3],
    tete: [i32; 3],
    heure: f32,
    m: &ContexteMonde,
    d: &Date,
    meteo_jour: &meteo::MeteoJour,
    r: &Reglages,
    relire: bool,
) -> Option<(Environnement, f32)> {
    let climat_ici = match lecture::climat_retenu(dimension, pieds) {
        Some(c) if !relire => c,
        _ => {
            let c = lecture::climat(host, level, pieds)?;
            lecture::retenir_climat(dimension, pieds, &c);
            c
        }
    };
    let env = lecture::environnement(host, level, tete, heure, m.ciel, &climat_ici, d, r);
    let t_amb = climat::ambiante(&env, d, meteo_jour, r);
    Some((env, t_amb))
}

/// Ce que le client montre du lieu (famille de climat, sous terre, neige autour, flocons) et l'air
/// que le sol des saisons note pour `/survie sol` et `/survie meteo`. Une seule écriture, pour le
/// joueur et pour le spectateur.
#[allow(clippy::too_many_arguments)]
fn montrer_le_lieu(
    host: &mut dyn ServerHost,
    level: LevelRef,
    uuid: u128,
    e: &mut etat::EtatJoueur,
    env: &Environnement,
    t_amb: f32,
    dimension: &str,
    tete: [i32; 3],
    r: &Reglages,
) {
    e.famille = env.famille as u8;
    e.sous_terre = env.sous_terre;
    // La neige autour du joueur, comptée par le sol des saisons : le client en éclaire l'image. Hors
    // de l'Overworld, aucune (F11).
    e.neige_sol = crate::jeu::sol::couverture_de(uuid, dimension);
    // Il neige ici d'après l'air du mod, et le jeu y dessinerait de la pluie : le client montre des
    // flocons (C1).
    let neige_ici = climat::neige_ici(env.precipitation, t_amb);
    e.neige_dessinee = r.modules.neige && neige_ici && level.is_raining_at(host, tete).unwrap_or(false);
    crate::jeu::sol::noter_ici(uuid, t_amb, env.precipitation && env.ciel_visible);
    crate::jeu::musique::noter_meteo(uuid, neige_ici, env.orage, env.ciel_visible);
    // La pluie des tropiques que le client dessine : le serveur décide (revue S1, F5). Une rivière
    // ou une plage d'un désert ou d'une savane, où le jeu dessine la pluie mais où le mod la retire
    // (`climat::famille_du_lieu`, `Famille::seche`) : le client la masque (retour en jeu du 16/12/2026).
    let actifs = meteo::tropiques(env.famille, r);
    let pluie_du_jeu = level.biome_properties(host, &env.biome).map(|p| p.has_precipitation).unwrap_or(true);
    let sec = r.modules.meteo && env.famille.seche() && pluie_du_jeu;
    e.tropiques = etat::code_tropiques(e.tropiques, actifs, r.modules.saisons, sec);
}

/// La première fois qu'un joueur est sous les tropiques, le mod lui présente leur pluie (revue E5) :
/// l'averse de 18 h et, saisons allumées, la mousson. Une fois par joueur.
fn prevenir_des_tropiques(host: &mut dyn ServerHost, player: PlayerRef, e: &mut etat::EtatJoueur) {
    if e.tropiques & etat::TROPIQUES_ACTIFS == 0 || e.tropiques & etat::TROPIQUES_CONSEIL != 0 {
        return;
    }
    let cle = if e.tropiques & etat::TROPIQUES_MOUSSON != 0 { "tropiques_conseil" } else { "tropiques_conseil_sans_mousson" };
    if player.tell(host, eau::message(cle, vec![])) == Ok(true) {
        e.tropiques |= etat::TROPIQUES_CONSEIL;
    }
}

/// Le vent du jour au lieu, puis celui du ressenti (`vent::vent_ressenti` : tempête comprise à
/// découvert, dans le monde principal ; la formule du refroidissement éolien plafonne à 90 km/h, la
/// forêt dense coupe la tempête dans `vent::part_du_lieu`). Le second est aussi celui que le HUD
/// montre (`EtatJoueur::vent`) ; le premier sert au modèle thermique et au séchage, que la tempête
/// ne change pas (revue F3 : la demande ne portait que sur le ressenti).
fn vents_du_lieu(
    dimension: &str,
    m: &ContexteMonde,
    d: &crate::domaine::saisons::Date,
    meteo_jour: &meteo::MeteoJour,
    env: &climat::Environnement,
    y: f64,
    r: &Reglages,
) -> (f32, f32) {
    if !r.modules.meteo {
        return (0.0, 0.0);
    }
    let du_jour = meteo::vent(meteo_jour, m.fraction_jour(), y);
    let monde_principal = dimension == lecture::OVERWORLD;
    let tempete = if monde_principal && env.ciel_visible {
        crate::jeu::vent::tempete_au_lieu(m, d, meteo_jour, &env.biome, env.sous_terre, y, r)
    } else {
        0.0
    };
    (du_jour, crate::domaine::vent::vent_ressenti(du_jour, tempete, env.ciel_visible, monde_principal))
}

/// La seconde d'un spectateur : l'air et le ressenti du lieu où il se trouve (à découvert, sans
/// vêtement ni feu compté), le calendrier et ce que le client montre du lieu ; le corps (chaleur,
/// mouillure, soif, faim) reste figé. Faux si rien n'a pu être lu ou écrit : l'appelant envoie
/// alors au moins le calendrier.
fn air_du_spectateur(host: &mut dyn ServerHost, player: PlayerRef, r: &Reglages) -> bool {
    let uuid = player.uuid();
    let entite = player.entity();
    let (Some(level), Some(position)) = (player.level(host), entite.position(host)) else {
        return false;
    };
    let tete = [position[0].floor() as i32, (position[1] + 1.2).floor() as i32, position[2].floor() as i32];
    let pieds = [tete[0], tete[1] - 1, tete[2]];
    let m = etat::monde();
    let (d, meteo_jour) = date_et_meteo(&m, r);
    let heure = crate::domaine::ambiance::ticks_vers_heure(level.day_time(host).unwrap_or(m.day_time));
    let dimension = player.dimension(host).map(|i| i.to_string()).unwrap_or_default();
    // Pas de lecture d'un état qu'une version plus récente du mod a écrit (revue cyber C1, C2).
    match host.attachments().saved(Holder::Player(uuid), JOUEUR.namespace, JOUEUR.name) {
        Ok(Some(c)) if etat::format_joueur_inconnu(&c) => return false,
        Ok(_) => {}
        Err(_) => return false,
    }
    let Some(mut e) = etat_ou_neuf(host, Holder::Player(uuid)) else {
        return false;
    };
    // Un spectateur traverse le monde vite : le climat se relit à chaque seconde.
    let Some((env, t_amb)) = air_du_lieu(host, level, &dimension, pieds, tete, heure, &m, &d, &meteo_jour, r, true) else {
        return false;
    };
    let (_, vent) = vents_du_lieu(&dimension, &m, &d, &meteo_jour, &env, position[1], r);
    let x = Exposition { vent_kmh: vent, mouillure: 0.0, tete_couverte: false, dans_eau: false, sources: 0.0, interieur: None };
    let t_res = climat::detail_ressenti(&env, t_amb, &x).total();
    if !t_amb.is_finite() || !t_res.is_finite() {
        return false;
    }
    e.t_amb = t_amb;
    // Bornes de la relecture (`etat::JOUEUR`) : l'affichage et la sauvegarde disent la même chose
    // (revue cyber du vent brûlant).
    e.t_res = t_res.clamp(-80.0, 120.0);
    e.abri = false;
    e.t_interieur = f32::NAN;
    caler_calendrier(&mut e, &m, &meteo_vue(&meteo_jour, env.famille, &d, climat::horloge(&env), r), vent);
    montrer_le_lieu(host, level, uuid, &mut e, &env, t_amb, &dimension, tete, r);
    ecrire_si_change(host, &JOUEUR, Holder::Player(uuid), e);
    true
}

/// Une seconde de la vie d'un joueur (flux 6.1 de l'architecture).
pub fn tick_joueur(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    // Givre et sprint interdit se recalculent à chaque seconde : un calcul sauté (module coupé,
    // spectateur, lecture impossible) ne doit pas les laisser figés.
    etat::modifier_memoire(uuid, |m| {
        m.givre = 0;
        m.sprint_interdit = false;
    });
    // La régénération se recalcule aussi : un calcul sauté ne la laisse pas coupée.
    couper_regeneration(player.entity().id(), uuid, false);
    // Les premières secondes après l'arrivée, rien ne part au client (voir `ATTENTE_D_ARRIVEE`) :
    // le corps attend, comme un calcul sauté.
    if en_arrivee(uuid) {
        return;
    }
    crate::jeu::fraicheur::nettoyer_conteneur(host, uuid);
    let r = etat::reglages();
    if !r.modules.temperature && !r.modules.hydratation && !r.modules.nutrition {
        envoyer_calendrier(host, player, &r);
        return;
    }
    if player.is_spectator(host).unwrap_or(false) {
        jeu_thermique::oublier(uuid);
        // L'air du lieu suit le spectateur (`/survie sol`, `/survie meteo`, HUD) ; son corps reste
        // figé (retour de la session des visuels, 16/12/2026).
        if !air_du_spectateur(host, player, &r) {
            envoyer_calendrier(host, player, &r);
        }
        return;
    }
    let creatif = player.is_creative(host).unwrap_or(false);
    let entite = player.entity();
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(position) = entite.position(host) else {
        return;
    };
    let Some(living) = host.living(entite) else {
        return;
    };
    let tete = [
        position[0].floor() as i32,
        (position[1] + 1.2).floor() as i32,
        position[2].floor() as i32,
    ];
    let pieds = [tete[0], tete[1] - 1, tete[2]];

    let m = etat::monde();
    let (d, meteo_jour) = date_et_meteo(&m, &r);
    let day_time = level.day_time(host).unwrap_or(m.day_time);
    let heure = crate::domaine::ambiance::ticks_vers_heure(day_time);
    let dimension = player
        .dimension(host)
        .map(|i| i.to_string())
        .unwrap_or_default();

    let Some(mut e) = lire(host, &JOUEUR, Holder::Player(uuid)) else {
        return;
    };
    let mut mem = etat::memoire(uuid);

    // Climat, abri et sources : toutes les 5 s, décalées d'un joueur à l'autre.
    let seconde = m.game_time / 20;
    let recherche = !mem.cherche || (seconde + (uuid % 5) as i64) % 5 == 0;
    let Some((env, t_amb)) = air_du_lieu(host, level, &dimension, pieds, tete, heure, &m, &d, &meteo_jour, &r, recherche)
    else {
        return;
    };
    if recherche {
        lecture::retenir_climat_autour(host, level, &dimension, pieds);
        // Le modèle thermique suit les pièces lui-même : la recherche d'abri ne sert qu'au modèle simple.
        let simple = r.modele_habitat == ModeleHabitat::Simple;
        mem.abri = if r.modules.habitat && simple {
            detecter(&lecture::LecteurMonde { host, level }, tete, 1000)
        } else {
            None
        };
        // En modèle thermique, la zone a déjà les blocs : on n'en relit aucun (O3).
        let thermique = r.modules.habitat && r.modele_habitat == ModeleHabitat::Thermique;
        let vues = if thermique { jeu_thermique::sources_vues(uuid, &dimension, tete, t_amb) } else { None };
        let (sources, feu) = vues.unwrap_or_else(|| lecture::sources_autour(host, level, tete, t_amb));
        mem.sources = chaleur_sources(&sources);
        mem.feu_proche = feu;
        mem.cherche = true;
    }

    let pieces = lecture::pieces_portees(host, living);
    let equipement = bilan(&pieces, t_amb);
    let dans_eau = entite.is_in_water(host).unwrap_or(false);
    let (vent_du_jour, vent) = vents_du_lieu(&dimension, &m, &d, &meteo_jour, &env, position[1], &r);
    let soleil = climat::soleil(env.ciel_visible, env.heure, env.precipitation);
    let thermique = r.modules.habitat && r.modele_habitat == ModeleHabitat::Thermique;
    let interieur = if thermique {
        let (maintenant, moyennes) = conditions_du_lieu(&env, &d, &meteo_jour, &r, vent_du_jour);
        let lu = jeu_thermique::seconde(
            host,
            level,
            &dimension,
            uuid,
            pieds,
            tete,
            env.ciel_visible,
            &maintenant,
            &moyennes,
        );
        if lu.is_none() && !maintenant.t_dehors.is_finite() {
            journal_une_fois(
                "thermique non finie",
                &format!(
                    "chaleur des blocs : conditions non finies à {pieds:?} ({})",
                    env.biome
                ),
            );
        }
        lu.and_then(|l| l.piece)
    } else {
        jeu_thermique::oublier(uuid);
        mem.abri
            .map(|a| temperature_interieure(t_amb, &a, mem.sources, soleil && a.part_verre > 0.0))
    };
    // Le rayonnement d'un feu proche se sent dehors en entier. Dans une pièce, le modèle thermique en
    // garde une part (l'air chaud compte le reste) ; le modèle simple l'a déjà mis dans la pièce.
    let sources = match (interieur.is_some(), thermique) {
        (false, _) => mem.sources,
        (true, true) => mem.sources * r.rayonnement_interieur,
        (true, false) => 0.0,
    };
    let x = Exposition {
        vent_kmh: vent,
        mouillure: e.mouillure,
        tete_couverte: equipement.tete_couverte,
        dans_eau,
        sources,
        interieur,
    };
    let detail = climat::detail_ressenti(&env, t_amb, &x);
    let t_res = detail.total();
    // Garde-fou : une valeur non finie venue du jeu ne doit pas empoisonner le corps.
    if !t_amb.is_finite() || !t_res.is_finite() {
        journal_une_fois(
            "climat non fini",
            &format!("climat non fini à {pieds:?} ({}) : tour ignoré", env.biome),
        );
        return;
    }
    mem.ressenti = detail;

    let sprint = entite.is_sprinting(host).unwrap_or(false);
    let activite = Activite {
        sprint,
        minage: mem.minage,
    };
    mem.minage = false;

    // Mouillure : la pluie mouille à découvert, pas la neige. Il neige ou il pleut d'après l'air du mod
    // (`climat::neige_ici`), pas d'après le biome du jeu (C1).
    let neige_ici = climat::neige_ici(env.precipitation, t_amb);
    let pluie_ici = env.precipitation && env.ciel_visible && !neige_ici;
    let sechage = Sechage {
        pluie_a_decouvert: pluie_ici && interieur.is_none(),
        nage: dans_eau,
        pres_du_feu: mem.feu_proche,
        au_soleil: soleil,
        t_amb,
        humidite: env.humidite,
        vent_kmh: if interieur.is_some() { 0.0 } else { vent_du_jour },
    };
    e.mouillure = corps::mouillure(e.mouillure, &sechage, equipement.impermeable, 1.0);

    // Maladie de l'eau (§9.4) : elle avance avant le corps, dont elle relève la cible (fièvre).
    let faim = player.food(host).map(|f| f.level as f32).unwrap_or(20.0);
    let malade = r.modules.hydratation && !creatif;
    let symptomes = if malade {
        let accessible = r.difficulte == Difficulte::Accessible;
        e.maladie
            .avancer(1.0, e.soif.niveau, faim, r.difficulte.facteur(), accessible);
        e.maladie.symptomes(seconde)
    } else {
        Symptomes {
            soif: 1.0,
            ..Symptomes::default()
        }
    };

    // Corps.
    let nourri = faim > SEUIL_MANQUE;
    let homeostasie = nourri && e.soif.niveau > SEUIL_MANQUE;
    if r.modules.temperature && !creatif {
        let cible = corps::cible(t_res, e.acclimatation, activite, &equipement, e.mouillure, &r) + symptomes.fievre;
        if e.chaleur_interne != 0.0 {
            // Tisane ou boisson fraîche : ±0,5 °C rendus sur 60 s.
            let part = e.chaleur_interne.signum() * (0.5 / 60.0_f32).min(e.chaleur_interne.abs());
            e.t_corps += part;
            e.chaleur_interne -= part;
        }
        e.t_corps = corps::pas(
            e.t_corps,
            cible,
            &equipement,
            e.mouillure,
            1.0,
            homeostasie,
            &r,
        );
        e.acclimatation = corps::acclimater(e.acclimatation, t_res, 1.0, &r);
    } else {
        e.t_corps += (37.0 - e.t_corps) * 0.05;
    }
    let etat_corps = e.etat_corps(&r);

    // Soif et nutrition.
    if r.modules.hydratation && !creatif {
        let besoins = Besoins {
            t_res,
            corps: etat_corps,
            sprint,
            minage: activite.minage,
            maladie: symptomes.soif,
        };
        let mult = hydratation::multiplicateur(&besoins) * r.difficulte.facteur();
        e.soif = hydratation::consommer(e.soif, mult, 1.0, r.secondes_par_point_soif);
        // Crise : le corps perd de l'eau d'un coup, et parfois ce qu'il a mangé.
        if symptomes.perte_eau > 0.0 {
            e.soif = hydratation::boire(
                e.soif,
                &Boisson {
                    hydratation: -symptomes.perte_eau,
                    reserve: 0.0,
                    eau: None,
                    chaleur: 0.0,
                },
            );
        }
        if symptomes.perte_faim > 0.0 {
            let niveau = (faim - symptomes.perte_faim).max(0.0) as i32;
            player.set_food_level(host, niveau);
        }
        if symptomes.perte_eau > 0.0 {
            let _ = entite.play_sound(host, "minecraft:entity.player.burp", 0.8, 0.5);
        }
        let sous_regeneration = host
            .effect_key("minecraft:regeneration")
            .and_then(|k| living.effect(host, k))
            .is_some();
        let coupee =
            hydratation::effets(&e.soif).regeneration_coupee || symptomes.regeneration_coupee;
        couper_regeneration(entite.id(), uuid, coupee && !sous_regeneration);
        eau::etiqueter_en_main(host, player);
    }
    if r.modules.nutrition && !creatif {
        let mult = if matches!(
            etat_corps,
            EtatCorps::Frissons | EtatCorps::Hypothermie | EtatCorps::HypothermieSevere
        ) {
            corps::FAIM_AU_FROID
        } else {
            1.0
        };
        nutrition::digerer(
            &mut e.nutrition,
            1.0,
            r.secondes_par_point_nutrition,
            mult * r.difficulte.facteur(),
        );
    }

    // Affichage et calendrier pour le client.
    e.t_amb = t_amb;
    e.t_res = t_res.clamp(-80.0, 120.0);
    e.abri = interieur.is_some();
    e.t_interieur = interieur.unwrap_or(f32::NAN);
    caler_calendrier(&mut e, &m, &meteo_vue(&meteo_jour, env.famille, &d, climat::horloge(&env), &r), vent);
    if dimension == lecture::OVERWORLD {
        noter_les_aubes(host, player, &mut e, &env, &d, heure, &meteo_jour, &r);
        crate::jeu::jour::conseiller_la_nuit(host, player, &mut e);
    }
    montrer_le_lieu(host, level, uuid, &mut e, &env, t_amb, &dimension, tete, &r);
    prevenir_des_tropiques(host, player, &mut e);

    // Effets.
    if !creatif {
        appliquer_effets(
            host, player, living, &e, etat_corps, &symptomes, seconde, &r, &mut mem,
        );
    }
    avertir(host, player, &e, etat_corps, &r, &mut mem, creatif);
    if r.modules.hydratation {
        dire_le_stade(host, player, &e, &mut mem);
    }

    ecrire_si_change(host, &JOUEUR, Holder::Player(uuid), e);
    etat::modifier_memoire(uuid, |g| *g = mem);
}

#[allow(clippy::too_many_arguments)]
fn appliquer_effets(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    living: LivingRef,
    e: &EtatJoueur,
    corps: EtatCorps,
    symptomes: &Symptomes,
    seconde: i64,
    r: &Reglages,
    mem: &mut etat::Memoire,
) {
    let toutes_les = |n: i64| seconde % n == 0;
    if r.modules.temperature {
        match corps {
            EtatCorps::MortFroid => {
                effet(host, living, "minecraft:slowness", 2);
                // Plus froid que l'hypothermie sévère : la fatigue de minage reste (G-F14).
                effet(host, living, "minecraft:mining_fatigue", 1);
                mem.givre = 139;
                if toutes_les(2) {
                    degats(host, living, DEGATS_FROID, 4.0, r);
                }
            }
            EtatCorps::HypothermieSevere => {
                effet(host, living, "minecraft:slowness", 1);
                effet(host, living, "minecraft:mining_fatigue", 1);
                mem.givre = 139;
                if toutes_les(4) {
                    degats(host, living, DEGATS_FROID, 1.0, r);
                }
            }
            EtatCorps::Hypothermie => {
                effet(host, living, "minecraft:slowness", 0);
                effet(host, living, "minecraft:mining_fatigue", 0);
                mem.givre = 80;
            }
            EtatCorps::Frissons => {
                // On brûle des calories : +30 % de faim environ.
                player.add_exhaustion(host, 0.012);
                mem.givre = 30;
            }
            EtatCorps::Normal | EtatCorps::Chaud => {
                // Frissons de fièvre : le corps se réchauffe vers la fièvre (§9.4).
                if maladie::frissons_de_fievre(e.t_corps, symptomes.fievre) {
                    player.add_exhaustion(host, 0.012);
                    mem.givre = mem.givre.max(30);
                }
            }
            EtatCorps::Hyperthermie => mem.sprint_interdit = true,
            EtatCorps::CoupDeChaleur => {
                mem.sprint_interdit = true;
                if seconde % 10 < 4 {
                    effet(host, living, "minecraft:nausea", 0);
                }
                if toutes_les(4) {
                    degats(host, living, DEGATS_CHAUD, 1.0, r);
                }
            }
            EtatCorps::MortChaud => {
                mem.sprint_interdit = true;
                effet(host, living, "minecraft:nausea", 0);
                if toutes_les(2) {
                    degats(host, living, DEGATS_CHAUD, 4.0, r);
                }
            }
        }
    }
    if r.modules.hydratation {
        let s = hydratation::effets(&e.soif);
        if s.sprint_interdit {
            mem.sprint_interdit = true;
        }
        if s.lenteur {
            effet(host, living, "minecraft:slowness", 0);
        }
        if s.degats && toutes_les(4) {
            degats(host, living, DEGATS_SOIF, 1.0, r);
        }
        let m = symptomes;
        if m.sprint_interdit {
            mem.sprint_interdit = true;
        }
        for (id, niveau) in [
            ("minecraft:hunger", m.faim),
            ("minecraft:weakness", m.faiblesse),
            ("minecraft:mining_fatigue", m.fatigue),
            ("minecraft:slowness", m.lenteur),
            ("minecraft:nausea", m.nausee as u8),
            ("minecraft:darkness", m.obscurite as u8),
        ] {
            if niveau > 0 {
                effet(host, living, id, niveau as i32 - 1);
            }
        }
    }
    if r.modules.nutrition {
        let j = &e.nutrition.jauges;
        if nutrition::malus(j[0]) > 0 {
            effet(
                host,
                living,
                "minecraft:mining_fatigue",
                nutrition::malus(j[0]) as i32 - 1,
            );
        }
        // Manque de protéines : -10 % puis -20 % des dégâts, comme le veut le §10. La faiblesse
        // vanilla retire 4 points bruts et laissait une épée de bois à zéro (G-F10).
        force_reduite(host, living, nutrition::malus(j[1]));
    } else {
        force_reduite(host, living, 0);
    }
}

/// Types de dégâts : le froid gèle ; la soif « dessèche » (message de mort vanilla
/// « … died from dehydration ») ; la chaleur n'a pas d'équivalent vanilla juste, `generic` évite
/// qu'une potion de résistance au feu protège du coup de chaleur.
const DEGATS_FROID: &str = "minecraft:freeze";
const DEGATS_SOIF: &str = "minecraft:dry_out";
const DEGATS_CHAUD: &str = "minecraft:generic";

/// Un conseil du mod : ce que le joueur doit savoir et faire. Le texte est écrit ici seulement ;
/// la barre d'action en dit un (le plus grave, `avertissement`), le carnet et les cartes de détail
/// celui de leur domaine (`conseil_corps`, `conseil_eau`, `conseils_nutrition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Avertissement {
    /// Rien à dire.
    Aucun = 0,
    HypothermieSevere = 1,
    CoupDeChaleur = 2,
    Deshydratation = 3,
    Hypothermie = 4,
    Hyperthermie = 5,
    Soif = 6,
    /// Hyperthermie portée par la fièvre (G-E4).
    Fievre = 7,
    Frissons = 8,
    Glucides = 9,
    Proteines = 10,
    Graisses = 11,
}

impl Avertissement {
    /// Du plus grave au moins grave : la barre d'action dit le premier présent.
    const PRIORITE: [Avertissement; 11] = [
        Avertissement::HypothermieSevere,
        Avertissement::CoupDeChaleur,
        Avertissement::Deshydratation,
        Avertissement::Hypothermie,
        Avertissement::Fievre,
        Avertissement::Hyperthermie,
        Avertissement::Soif,
        Avertissement::Frissons,
        Avertissement::Glucides,
        Avertissement::Proteines,
        Avertissement::Graisses,
    ];

    /// Le code gardé en mémoire pour ne dire un avertissement qu'au changement.
    pub fn code(self) -> u8 {
        self as u8
    }

    fn rang(self) -> usize {
        Self::PRIORITE.iter().position(|a| *a == self).unwrap_or(usize::MAX)
    }

    /// Les clés du constat et du remède (revue E12) : le texte n'existe que dans les fichiers de
    /// langue. La barre d'action et les cartes disent les deux ; une page du carnet, qui montre déjà
    /// l'état, dit le remède.
    pub fn cles(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Avertissement::Aucun => return None,
            Avertissement::HypothermieSevere => ("avert_hypothermie_severe", "avert_hypothermie_severe_remede"),
            Avertissement::CoupDeChaleur => ("avert_coup_de_chaleur", "avert_coup_de_chaleur_remede"),
            Avertissement::Deshydratation => ("avert_deshydratation", "avert_deshydratation_remede"),
            Avertissement::Hypothermie => ("avert_hypothermie", "avert_hypothermie_remede"),
            Avertissement::Fievre => ("avert_fievre", "avert_fievre_remede"),
            Avertissement::Hyperthermie => ("avert_hyperthermie", "avert_hyperthermie_remede"),
            Avertissement::Soif => ("avert_soif", "avert_soif_remede"),
            Avertissement::Frissons => ("avert_frissons", "avert_frissons_remede"),
            Avertissement::Glucides => ("avert_glucides", "avert_glucides_remede"),
            // Les œufs ne se mangent pas en jeu : viande et poisson portent les protéines.
            Avertissement::Proteines => ("avert_proteines", "avert_proteines_remede"),
            // Sans graisses, on a froid plus vite : le joueur doit le savoir avant de frissonner (G-E8).
            Avertissement::Graisses => ("avert_graisses", "avert_graisses_remede"),
        })
    }

    /// Le texte entier, pour la barre d'action (serveur) : « Vous avez soif : vous ne pouvez plus
    /// courir. Buvez. », traduit par le jeu du joueur.
    pub fn message(self) -> Option<Text> {
        self.cles()
            .map(|(constat, remede)| eau::message(constat, vec![]).append(Text::literal(" ")).append(eau::message(remede, vec![])))
    }

    /// Le texte entier dans la langue du client (cartes de détail).
    pub fn texte(self, l: &crate::jeu::langue::Langue) -> String {
        self.cles().map(|(constat, remede)| format!("{} {}", l.texte(constat), l.texte(remede))).unwrap_or_default()
    }

    /// Ce qu'il faut faire, dans la langue du client : « Buvez. »
    pub fn remede(self, l: &crate::jeu::langue::Langue) -> String {
        self.cles().map(|(_, remede)| l.texte(remede)).unwrap_or_default()
    }
}

/// Le conseil du corps (module température), s'il y en a un.
pub(crate) fn conseil_corps(e: &EtatJoueur, corps: EtatCorps, r: &Reglages) -> Option<Avertissement> {
    if !r.modules.temperature {
        return None;
    }
    Some(match corps {
        EtatCorps::MortFroid | EtatCorps::HypothermieSevere => Avertissement::HypothermieSevere,
        EtatCorps::MortChaud | EtatCorps::CoupDeChaleur => Avertissement::CoupDeChaleur,
        EtatCorps::Hypothermie => Avertissement::Hypothermie,
        // La fièvre peut, à elle seule, porter le corps au-dessus de 38 °C, même par grand froid (G-E4).
        EtatCorps::Hyperthermie if r.modules.hydratation && e.maladie.symptomes(0).fievre > 0.0 => {
            Avertissement::Fievre
        }
        EtatCorps::Hyperthermie => Avertissement::Hyperthermie,
        EtatCorps::Frissons => Avertissement::Frissons,
        EtatCorps::Normal | EtatCorps::Chaud => return None,
    })
}

/// Le conseil de l'eau (module hydratation), s'il y en a un.
pub(crate) fn conseil_eau(e: &EtatJoueur, r: &Reglages) -> Option<Avertissement> {
    if !r.modules.hydratation {
        return None;
    }
    let s = hydratation::effets(&e.soif);
    if s.degats {
        Some(Avertissement::Deshydratation)
    } else if s.sprint_interdit {
        Some(Avertissement::Soif)
    } else {
        None
    }
}

/// Un conseil par groupe en manque qui a un effet (module nutrition).
pub(crate) fn conseils_nutrition(e: &EtatJoueur, r: &Reglages) -> Vec<Avertissement> {
    if !r.modules.nutrition {
        return Vec::new();
    }
    let j = &e.nutrition.jauges;
    [(0, Avertissement::Glucides), (1, Avertissement::Proteines), (3, Avertissement::Graisses)]
        .into_iter()
        .filter(|(i, _)| nutrition::malus(j[*i]) > 0)
        .map(|(_, a)| a)
        .collect()
}

/// Ce que le joueur doit savoir, dans l'ordre de gravité : le plus grave seul est dit.
pub(crate) fn avertissement(e: &EtatJoueur, corps: EtatCorps, r: &Reglages) -> Avertissement {
    conseil_corps(e, corps, r)
        .into_iter()
        .chain(conseil_eau(e, r))
        .chain(conseils_nutrition(e, r))
        .min_by_key(|a| a.rang())
        .unwrap_or(Avertissement::Aucun)
}

/// Dit le stade de la maladie quand il change, avant tout autre avertissement : l'aggravation par
/// son conseil, le mieux par « vous allez mieux ». Le stade caché (incubation) ne se dit pas.
fn dire_le_stade(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    e: &EtatJoueur,
    mem: &mut etat::Memoire,
) {
    let stade = match e.maladie.stade() {
        Stade::Incubation => Stade::Saine,
        s => s,
    };
    let avant = mem.stade_dit;
    if stade as u8 == avant {
        return;
    }
    mem.stade_dit = stade as u8;
    let cle = if stade as u8 > avant {
        crate::jeu::langue::cle_message_stade(stade)
    } else {
        Some(crate::jeu::langue::cle_stade_mieux(stade))
    };
    if let Some(cle) = cle {
        let _ = player.action_bar(host, eau::message(cle, vec![]));
    }
}

/// Dit l'avertissement dans la barre d'action, une fois, quand il change.
fn avertir(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    e: &EtatJoueur,
    corps: EtatCorps,
    r: &Reglages,
    mem: &mut etat::Memoire,
    creatif: bool,
) {
    let a = if creatif { Avertissement::Aucun } else { avertissement(e, corps, r) };
    if a.code() != mem.avertissement {
        mem.avertissement = a.code();
        if let Some(texte) = a.message() {
            let _ = player.action_bar(host, texte);
        }
    }
}

/// Le joueur a fini de manger ou de boire un objet.
/// `entite` est le numéro d'une bête ; pour un joueur le jeu ne le donne pas (`None`), et c'est le
/// joueur qui agit.
pub fn objet_consomme(host: &mut dyn ServerHost, entite: Option<i32>, stack: &ItemStack) {
    if entite.is_some() {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    let uuid = player.uuid();
    let objet = stack.item().id(host);
    let r = etat::reglages();
    // En créatif, on ne tombe pas malade : la maladie se déclarerait au retour en survie.
    let creatif = player.is_creative(host).unwrap_or(false);
    let Some(mut e) = lire(host, &JOUEUR, Holder::Player(uuid)) else {
        return;
    };
    let mut change = false;
    // Un aliment avarié (§10 C, lot E) rend malade comme la chair putréfiée et ne nourrit qu'à
    // moitié. Son âge se compte à la bouchée, à la température du joueur.
    let avarie = !creatif
        && crate::jeu::fraicheur::temperature_de(&e).is_some_and(|t| crate::jeu::fraicheur::avarie(host, stack, t));
    if avarie {
        contaminer_par(
            &mut e,
            uuid,
            Provenance::Marais.risque(r.chance_contamination),
            maladie::GRAVITE_AVARIE,
            &r,
            true,
        );
        eau::dire(host, player, "aliment_avarie", vec![]);
        change = true;
    }
    if r.modules.hydratation {
        // Une bouteille d'eau dit d'où vient son eau ; une autre potion ne désaltère pas. Une
        // gourde dit son contenu ; une tisane refroidie ne réchauffe plus (lot B).
        let (bu_id, bu) = match gourde::ce_qui_est_bu(host, stack, etat::game_time()) {
            Some((id, b)) => (id, Some(b)),
            None => (objet.clone(), None),
        };
        let objet = bu_id;
        if let Some(b) = bu {
            e.soif = hydratation::boire(e.soif, &b);
            e.chaleur_interne = (e.chaleur_interne + b.chaleur).clamp(-5.0, 5.0);
            if let Some(p) = b.eau
                && !creatif
            {
                contaminer(
                    &mut e,
                    uuid,
                    p.risque(r.chance_contamination),
                    p.gravite(),
                    &r,
                );
            }
            change = true;
        }
        // La chair putréfiée rend malade comme une eau de marais.
        if objet == "minecraft:rotten_flesh" && !creatif {
            contaminer_par(
                &mut e,
                uuid,
                Provenance::Marais.risque(r.chance_contamination),
                maladie::GRAVITE_AVARIE,
                &r,
                true,
            );
            change = true;
        }
        let remede = maladie::remede(&objet);
        if remede != maladie::Remede::default() {
            e.maladie.prendre(remede);
            change = true;
        }
    }
    let part = if avarie { crate::domaine::conservation::PART_AVARIE } else { 1.0 };
    if r.modules.nutrition && nutrition::manger_en_partie(&mut e.nutrition, &objet, part) {
        change = true;
    }
    if change {
        ecrire_si_change(host, &JOUEUR, Holder::Player(uuid), e);
    }
}

/// Tire au sort une contamination ; l'incubation dure de 4 à 8 minutes.
fn contaminer(e: &mut EtatJoueur, uuid: u128, risque: f32, gravite: f32, r: &Reglages) {
    contaminer_par(e, uuid, risque, gravite, r, false);
}

/// La contamination, et sa cause : un aliment avarié ou l'eau (E17 du lot E).
fn contaminer_par(e: &mut EtatJoueur, uuid: u128, risque: f32, gravite: f32, r: &Reglages, avarie: bool) {
    let mut h = Hasard::new(etat::game_time() as u64 ^ uuid as u64 ^ (uuid >> 64) as u64 ^ *SECRET);
    if h.fraction() < risque {
        e.maladie.avarie = avarie;
        let incubation = 240.0 + 240.0 * h.fraction();
        e.maladie.contaminer(
            gravite,
            incubation,
            r.difficulte.facteur(),
            r.difficulte == Difficulte::Accessible,
        );
    }
}

/// Secondes réelles entre deux heures de l'horloge de `dimension` (nuit dormie) : avec le jour des
/// saisons, les tics de l'Overworld ne durent pas tous un tic réel (`domaine::jour`). Une autre
/// dimension garde ses tics (F10). Jamais négatif.
pub fn secondes_reelles(dimension: &str, avant: i64, apres: i64) -> i64 {
    if dimension != lecture::OVERWORLD {
        return apres.saturating_sub(avant).max(0) / 20;
    }
    let m = etat::monde();
    // Soustraction saturée : un autre mod peut passer des valeurs extrêmes (JOUR-m2).
    m.tics_reels(apres).saturating_sub(m.tics_reels(avant)).max(0) / 20
}

/// La nuit saute dans la dimension `dimension` (`sleep_finished_time`) de `secondes` de jeu : les
/// foyers brûlent leur bois, la pièce de chaque dormeur passe la nuit minute par minute, puis le
/// réveil se paie si l'air y est vicié (O8 d ; lot C, revues S4, F5, E3, E13).
/// Une nuit au lit annoncée par `sleep_finished_time` : la dimension, l'heure du coucher et les
/// dormeurs. Le saut lui-même, réglages des mods compris, est entendu par `time_skip` (S12).
struct NuitAnnoncee {
    dimension: String,
    depuis: i64,
    game_time: i64,
    dormeurs: Vec<u128>,
}

static NUIT: Mutex<Option<NuitAnnoncee>> = Mutex::new(None);

/// `sleep_finished_time` : retient les dormeurs ; le temps se compte au saut (`temps_saute`).
pub fn nuit_annoncee(host: &mut dyn ServerHost, dimension: &str, depuis: i64) {
    let Some(level) = host.level(dimension) else { return };
    let dormeurs: Vec<u128> = level
        .online_players(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| LivingRef::new(p.entity()).is_sleeping(host).unwrap_or(false))
        .map(|p| p.uuid())
        .collect();
    *etat::verrou(&NUIT) = Some(NuitAnnoncee { dimension: dimension.to_string(), depuis, game_time: etat::game_time(), dormeurs });
}

/// `time_skip` : l'horloge saute de `from` à `to`. Si c'est la nuit annoncée, elle passe en temps
/// réel (pièces, foyers, réveil), et les dormeurs de l'Overworld lisent au réveil la durée de la nuit.
pub fn temps_saute(host: &mut dyn ServerHost, dimension: &str, from: i64, to: i64, cause: &str) {
    let Some(nuit) = etat::verrou(&NUIT).take() else { return };
    if nuit.dimension != dimension || nuit.depuis != from || nuit.game_time != etat::game_time() {
        return;
    }
    static CAUSE_ECRITE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !CAUSE_ECRITE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        journal(&format!("nuit au lit : l'horloge saute de {from} à {to} (cause « {cause} »)"));
    }
    let secondes = secondes_reelles(dimension, from, to);
    nuit_sautee(host, dimension, secondes, &nuit.dormeurs);
    if dimension != lecture::OVERWORLD {
        return;
    }
    let m = etat::monde();
    if !m.reglage_ciel.actif {
        return;
    }
    // Le temps dormi à l'horloge réelle : 1 000 tics par heure (`jour::TICS_PAR_JOUR` / 24).
    let dormi = m.tics_reels(to).saturating_sub(m.tics_reels(from)).max(0) as f32 / 1_000.0;
    let ligne = crate::jeu::jour::ligne_du_reveil(dormi, &m.ciel_a(to));
    for uuid in nuit.dormeurs {
        if let Some(p) = host.player(uuid) {
            let _ = p.action_bar(host, ligne.clone());
        }
    }
}

fn nuit_sautee(host: &mut dyn ServerHost, dimension: &str, secondes: i64, dormeurs: &[u128]) {
    if secondes <= 0 {
        return;
    }
    let secondes = secondes.min(24_000 / 20) as u32;
    let Some(level) = host.level(dimension) else { return };
    let r = etat::reglages();
    let thermique = r.modules.habitat && r.modele_habitat == ModeleHabitat::Thermique;
    if thermique {
        let restes = crate::jeu::foyer::restes(host, level);
        let tic = etat::game_time();
        for uuid in dormeurs {
            jeu_thermique::nuit(*uuid, secondes as f32, &restes, tic);
        }
    }
    crate::jeu::foyer::nuit(host, level, secondes);
    if thermique {
        for uuid in dormeurs {
            crate::jeu::air::reveil(host, *uuid);
        }
    }
}

/// Une nuit au lit fait reculer la maladie, une fois par jour de jeu : se coucher et se relever en
/// boucle ne soigne pas. Pendant l'incubation, la baisse s'applique sans rien dire.
pub fn nuit_au_lit(host: &mut dyn ServerHost, uuid: u128) {
    let r = etat::reglages();
    let Some(mut e) = lire(host, &JOUEUR, Holder::Player(uuid)) else {
        return;
    };
    // La pièce passe la nuit quand la nuit saute vraiment (`nuit_sautee`, revue S4), pas ici :
    // ce hook part aussi quand les autres joueurs ne dorment pas.
    // Bien nourri : un cœur d'absorption au réveil (§10, G-F10).
    if r.modules.nutrition
        && nutrition::bien_nourri(&e.nutrition)
        && let Some(l) = host.player(uuid).and_then(|p| host.living(p.entity()))
        && l.absorption(host).unwrap_or(0.0) < 2.0
    {
        let _ = l.set_absorption(host, 2.0);
    }
    // Module coupé : la maladie est figée, le lit ne la soigne pas (G-F5).
    if !r.modules.hydratation {
        return;
    }
    let jour = etat::monde().jour();
    if e.maladie.gravite <= 0.0 || e.jour_soin_lit == jour {
        return;
    }
    let cachee = e.maladie.stade() == Stade::Incubation;
    e.maladie.soigner(maladie::NUIT_AU_LIT);
    e.jour_soin_lit = jour;
    let stade = e.maladie.stade();
    ecrire_si_change(host, &JOUEUR, Holder::Player(uuid), e);
    if cachee {
        return;
    }
    // Le message du lit remplace celui du changement de stade.
    let vu = if stade == Stade::Incubation {
        Stade::Saine
    } else {
        stade
    };
    etat::modifier_memoire(uuid, |m| m.stade_dit = vu as u8);
    if let Some(p) = host.player(uuid) {
        let cle = if stade == Stade::Saine { "repos_gueri" } else { "repos_bien" };
        eau::dire(host, p, cle, vec![]);
    }
}

/// Réapparition : le corps et la soif repartent à neuf.
pub fn reapparition(host: &mut dyn ServerHost, uuid: u128, mort: bool) {
    if !mort {
        return;
    }
    let Some(mut e) = lire(host, &JOUEUR, Holder::Player(uuid)) else {
        return;
    };
    e.reapparition();
    ecrire_si_change(host, &JOUEUR, Holder::Player(uuid), e);
    etat::modifier_memoire(uuid, |m| *m = etat::Memoire::default());
    // L'ancienne entité du joueur quitte la table de la régénération coupée tout de suite (P2-m5).
    depart(uuid);
}

// ---------------------------------------------------------------- bêtes

/// Toutes les 200 ticks (10 s), chaque bête suivie.
const PERIODE_BETE: i64 = 200;

/// L'étiquette d'entité d'une bête d'élevage : née d'un couple, nourrie à la main ou au râtelier
/// (A1 du lot E). Elle se garde avec la bête.
pub const ETIQUETTE_ELEVAGE: &str = "realistic_survival.elevage";

/// Température d'un point du monde, sans la personne (pas de vent ni de soleil ressentis). Ne
/// lit que le monde : elle sert aussi au contrôle d'apparition, dont l'hôte est en lecture seule.
fn temperature_au_point(host: &dyn mod_api::Host, level: LevelRef, dimension: &str, pos: [i32; 3], r: &Reglages) -> Option<(f32, Date)> {
    let m = etat::monde();
    let (d, meteo_jour) = date_et_meteo(&m, r);
    let c = match lecture::climat_retenu(dimension, pos) {
        Some(c) => c,
        None => {
            let c = lecture::climat(host, level, pos)?;
            lecture::retenir_climat(dimension, pos, &c);
            c
        }
    };
    let heure = crate::domaine::ambiance::ticks_vers_heure(m.day_time);
    let env = lecture::environnement(host, level, pos, heure, m.ciel, &c, &d, r);
    Some((climat::ambiante(&env, &d, &meteo_jour, r), d))
}

/// Température d'un lieu de stockage (coffre, tonneau) : celle de la pièce que la chaleur suit déjà
/// (un joueur à côté), sinon celle du lieu, cave comprise (§10 C, lot E). Le coffre est un bloc
/// plein : c'est l'air de la pièce contre lui qui compte (revue « frigo »).
pub(crate) fn temperature_de_stockage(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    pos: [i32; 3],
) -> Option<f32> {
    stockage_suivi_ou_lieu(dimension, pos, || {
        let r = etat::reglages();
        temperature_au_point(host, level, dimension, pos, &r).map(|(t, _)| t)
    })
}

/// La règle de `temperature_de_stockage`, sans le jeu : la pièce suivie contre le rangement
/// (`thermique::rangement_suivi`), sinon `lieu`, lu seulement alors.
fn stockage_suivi_ou_lieu(
    dimension: &str,
    pos: [i32; 3],
    lieu: impl FnOnce() -> Option<f32>,
) -> Option<f32> {
    jeu_thermique::rangement_suivi(dimension, pos).or_else(lieu)
}

/// L'apparition naturelle d'une bête de la table (`elevage::ESPECES`) est-elle refusée ici ? Oui
/// quand la température du lieu est hors de sa plage de survie (Kolann, 15/12/2026 : « c'est mieux
/// si il n'apparaissent pas »). Seule l'apparition naturelle est concernée : un œuf, une commande,
/// une naissance, un générateur et la génération des chunks passent.
pub fn apparition_refusee(host: &dyn mod_api::Host, level: LevelRef, dimension: &str, kind: &str, pos: [i32; 3]) -> bool {
    let r = etat::reglages();
    if !r.modules.elevage || elevage::espece(kind).is_none() {
        return false;
    }
    use std::sync::atomic::Ordering::Relaxed;
    let Some((t, _)) = temperature_au_point(host, level, dimension, pos, &r) else {
        APPARITIONS.2.fetch_add(1, Relaxed);
        return false;
    };
    // La plus froide des températures vues, en dixièmes de degré : de quoi juger la règle en jeu.
    APPARITIONS.3.fetch_min((t * 10.0).round() as i64, Relaxed);
    let refus = !elevage::peut_apparaitre(kind, t);
    if refus { &APPARITIONS.1 } else { &APPARITIONS.0 }.fetch_add(1, Relaxed);
    refus
}

/// Apparitions naturelles d'une bête de la table, permises et refusées depuis le lancement : la
/// commande `survie elevage` les montre (le mod se laisse observer).
static APPARITIONS: (
    std::sync::atomic::AtomicU64,
    std::sync::atomic::AtomicU64,
    std::sync::atomic::AtomicU64,
    std::sync::atomic::AtomicI64,
) = (
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicI64::new(i64::MAX),
);

/// L'état de l'élevage pour `survie elevage` : grâce, apparitions permises et refusées, traduit côté client.
pub fn bilan_elevage() -> Text {
    use std::sync::atomic::Ordering::Relaxed;
    let m = etat::monde();
    let grace = match m.elevage_depuis {
        None => eau::message("cmd_elevage_inactif", vec![]),
        Some(debut) if elevage::en_grace(debut, m.jour()) => eau::message(
            "cmd_elevage_grace",
            vec![Text::literal(debut.saturating_add(elevage::GRACE_JOURS).saturating_add(1).to_string())],
        ),
        _ => eau::message("cmd_elevage_actif", vec![]),
    };
    let froid = match APPARITIONS.3.load(Relaxed) {
        i64::MAX => Text::literal(""),
        d => eau::message("cmd_elevage_plus_froid", vec![crate::jeu::format::nombre_texte(d as f32 / 10.0, 1)]),
    };
    eau::message(
        "cmd_elevage_bilan",
        vec![
            grace,
            Text::literal(APPARITIONS.0.load(Relaxed).to_string()),
            Text::literal(APPARITIONS.1.load(Relaxed).to_string()),
            Text::literal(APPARITIONS.2.load(Relaxed).to_string()),
            froid,
        ],
    )
}

const BETES_PAR_TICK: u32 = 20;
static TICK_BETES: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static BETES_CE_TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static DETRESSE: std::sync::OnceLock<mod_api::ParticleKey> = std::sync::OnceLock::new();

/// La particule de la détresse d'une bête (E1), retenue à l'enregistrement.
pub fn retenir_detresse(cle: mod_api::ParticleKey) {
    let _ = DETRESSE.set(cle);
}

fn place_pour_une_bete(maintenant: i64) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    if TICK_BETES.swap(maintenant, Relaxed) != maintenant {
        BETES_CE_TICK.store(0, Relaxed);
    }
    BETES_CE_TICK.fetch_add(1, Relaxed) < BETES_PAR_TICK
}

/// Une bête d'élevage (A1) : nommée, tenue en laisse, apprivoisée, née d'un couple ou déjà nourrie
/// (étiquette), ou à 16 blocs d'une litière ou d'un râtelier garni.
fn est_d_elevage(host: &dyn mod_api::Host, ent: mod_api::EntityRef, level: LevelRef, p: [i32; 3]) -> bool {
    let vivant = LivingRef::new(ent);
    ent.tags(host).is_some_and(|t| t.iter().any(|t| t == ETIQUETTE_ELEVAGE))
        || vivant.is_tamed(host).unwrap_or(false)
        || vivant.owner(host).is_some()
        || matches!(ent.leash_holder(host), Some(mod_api::LeashHolder::Entity(_) | mod_api::LeashHolder::Knot(_)))
        || host.mob(ent).and_then(|m| m.persistence_required(host)).unwrap_or(false)
        || crate::jeu::reserves::dans_une_etable(level, p)
}

/// Les causes de stress, en mots (« froid, pas de fourrage »), pour l'état et l'avertissement (E1).
fn causes_en_mots(causes: u8) -> Text {
    let mots: Vec<Text> = [
        (elevage::CAUSE_FROID, "cause_froid"),
        (elevage::CAUSE_CHALEUR, "cause_chaleur"),
        (elevage::CAUSE_FAIM, "cause_faim"),
        (elevage::CAUSE_CIEL, "cause_ciel"),
        (elevage::CAUSE_AIR, "cause_air"),
    ]
    .into_iter()
    .filter(|(b, _)| causes & b != 0)
    .map(|(_, cle)| eau::message(cle, vec![]))
    .collect();
    crate::jeu::format::joindre(mots, ", ")
}

pub fn tick_bete(host: &mut dyn ServerHost, dimension: &str, id: u32, kind: &str) {
    // Le test de période d'abord, sans verrou ni copie : ce hook passe à chaque tick de chaque bête.
    let maintenant = etat::game_time();
    if (maintenant + id as i64).rem_euclid(PERIODE_BETE) != 0 {
        return;
    }
    let Some(espece) = elevage::espece(kind) else {
        return;
    };
    let r = etat::reglages();
    if !r.modules.elevage {
        return;
    }
    // Un grand élevage ne doit pas manger le tick : au plus BETES_PAR_TICK bêtes, et rien si le
    // serveur est en retard. Une bête sautée repasse dix secondes plus tard (G-C10).
    if !host.server_has_time() || !place_pour_une_bete(maintenant) {
        return;
    }
    let Some(ent) = host.entity(id) else { return };
    let Some(level) = ent.level(host) else { return };
    let Some(p) = ent.block_position(host) else {
        return;
    };
    let Some((t_dehors, d)) = temperature_au_point(host, level, dimension, p, &r) else {
        return;
    };
    let Some(calendrier) = etat::calendrier() else { return };
    // Une étable que la chaleur simule déjà (un joueur à côté) donne sa température et l'abri (O9).
    let etable = jeu_thermique::piece_suivie(dimension, p);
    let t = etable.unwrap_or(t_dehors);
    let Some(mut b) = lire(host, &BETE, Holder::Entity(id)) else {
        return;
    };
    let jours = if b.dernier == 0 {
        0.0
    } else {
        (maintenant.saturating_sub(b.dernier).max(0) as f32 / 24_000.0).min(0.05)
    };
    b.dernier = maintenant;
    let elevage_ici = est_d_elevage(host, ent, level, p);
    // L'hiver de l'Overworld, une bête d'élevage mange au râtelier visible à 8 blocs qui a son
    // fourrage, ou à la main (A1, F13) ; la faune sauvage s'en passe.
    let overworld = dimension == "minecraft:overworld";
    let faim = elevage::faim_d_hiver(&espece, d.saison, elevage_ici, overworld);
    let nourrie = !faim || b.nourrie_jusqua > calendrier || {
        let yeux = ent.eye_position(host).unwrap_or([p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5]);
        let a_mange = crate::jeu::reserves::nourrir(host, level, p, yeux, espece.fourrage);
        if a_mange {
            b.nourrie_jusqua = calendrier.saturating_add(crate::domaine::reserves::REPAS);
            let _ = ent.add_tag(host, ETIQUETTE_ELEVAGE);
        }
        a_mange
    };
    // Une bête dans une pièce chauffée suivie ou près d'une litière ou d'un râtelier est dans une
    // étable : elle compte comme ayant le ciel (A3).
    let ciel = lecture::lumiere_ciel(host, level, [p[0], p[1] + 1, p[2]]) > 0
        || etable.is_some()
        || crate::jeu::reserves::dans_une_etable(level, p);
    // La litière réchauffe la bête couchée dessus sous un toit (§10 B, lot E).
    let litiere = crate::jeu::reserves::sur_litiere(host, level, p)
        && (etable.is_some() || !level.can_see_sky(host, [p[0], p[1] + 1, p[2]]).unwrap_or(true));
    let conditions = elevage::Conditions {
        t,
        saison: d.saison,
        ciel,
        nourrie,
        abritee: etable.is_some(),
        tondu: false,
        litiere,
    };
    let air = if r.modules.air { jeu_thermique::air_suivi(dimension, [p[0], p[1] + 1, p[2]]) } else { None };
    let stress_air = air.map_or(0.0, crate::domaine::air::stress_par_jour);
    b.causes = elevage::causes(&espece, &conditions) | if stress_air > 0.0 { elevage::CAUSE_AIR } else { 0 };
    // Trois jours de grâce depuis que le stress s'est allumé dans ce monde (A2).
    if elevage_en_grace() {
        ecrire(host, &BETE, Holder::Entity(id), b);
        return;
    }
    b.stress = elevage::stress(&espece, b.stress, &conditions, jours);
    // Une étable close à l'air vicié stresse ses bêtes (§8.4, lot C).
    b.stress = (b.stress + stress_air * jours).clamp(0.0, 100.0);
    let effets = elevage::effets(b.stress);
    // Hors de la plage de survie, la bête meurt en quelques heures (Kolann, 15/12/2026).
    let par_jour = effets.degats_par_jour + elevage::degats_hors_survie(&espece, elevage::temperature_sentie(&espece, &conditions));
    // Les dégâts s'accumulent et frappent par cœur entier : un coup toutes les dix secondes ferait
    // clignoter et crier la bête sans cesse (G-F9). Le facteur de difficulté s'applique.
    let mut coup = 0.0;
    if par_jour > 0.0 && jours > 0.0 {
        b.degats += par_jour * jours * r.difficulte.facteur();
        if b.degats >= 2.0 {
            coup = 2.0;
            b.degats -= 2.0;
        }
    } else {
        b.degats = 0.0;
    }
    let jour = calendrier.div_euclid(24_000);
    let prevenir = coup > 0.0 && b.dit_jour != jour;
    if prevenir {
        b.dit_jour = jour;
    }
    ecrire(host, &BETE, Holder::Entity(id), b);
    // La détresse se voit au-dessus de 60 (E1).
    if b.stress >= elevage::SEUIL_DETRESSE
        && let (Some(cle), Some(yeux)) = (DETRESSE.get(), ent.eye_position(host))
    {
        let options = mod_api::ParticleOptions::simple(*cle);
        let _ = level.send_particles(host, &options, None, [yeux[0], yeux[1] + 0.5, yeux[2]], [0.3, 0.2, 0.3], 0.0, 2);
    }
    if prevenir {
        prevenir_l_eleveur(host, ent, level, kind, b.causes);
    }
    if coup > 0.0
        && let Some(l) = host.living(ent)
    {
        let _ = l.entity().hurt(host, "minecraft:generic", coup, None, None);
    }
}

/// Une bête souffre pour la première fois du jour : son maître, sinon le joueur le plus proche à
/// 32 blocs, l'apprend une fois (E1).
fn prevenir_l_eleveur(host: &mut dyn ServerHost, ent: mod_api::EntityRef, level: LevelRef, kind: &str, causes: u8) {
    let Some(ici) = ent.position(host) else { return };
    let maitre = LivingRef::new(ent).owner(host).and_then(|u| host.player(u));
    let proche = || {
        level
            .online_players(host)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| {
                let q = p.entity().position(host)?;
                let d2 = (q[0] - ici[0]).powi(2) + (q[1] - ici[1]).powi(2) + (q[2] - ici[2]).powi(2);
                (d2 <= 32.0 * 32.0).then_some((d2, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p)
    };
    let Some(joueur) = maitre.or_else(proche) else { return };
    let nom = ent.name(host).map(Text::literal).unwrap_or_else(|| {
        let (ns, chemin) = kind.split_once(':').unwrap_or(("minecraft", kind));
        Text::translate(format!("entity.{ns}.{chemin}"), vec![])
    });
    eau::ecrire(host, joueur, "bete_souffre", vec![nom, causes_en_mots(causes)]);
}

/// Accroupi, main droite vide, un clic droit sur une bête dit son état et ses causes de stress, et
/// sa plage de confort (E1). L'hiver, sa nourriture tendue la nourrit pour la journée (A1). Vrai si
/// le clic s'arrête là.
pub fn bete_cliquee(host: &mut dyn ServerHost, player: PlayerRef, id: i32, kind: &str, main: mod_api::Hand, stack: Option<&ItemStack>) -> bool {
    let r = etat::reglages();
    if !r.modules.elevage || main != mod_api::Hand::Main {
        return false;
    }
    // Un spectateur n'inspecte pas les bêtes (contre-revue passe 5, P5-E-m1).
    if player.is_spectator(host).unwrap_or(false) {
        return false;
    }
    let Some(espece) = elevage::espece(kind) else { return false };
    let Ok(id) = u32::try_from(id) else { return false };
    let Some(ent) = host.entity(id) else { return false };
    let Some(mut b) = lire(host, &BETE, Holder::Entity(id)) else { return false };
    match stack {
        // L'inspection se fait à mains nues : l'autre main garde son clic (P5-E-m1).
        None if player.entity().is_shift_key_down(host).unwrap_or(false)
            && crate::jeu::bouilloire::main_nue(host, player, main, stack) =>
        {
            let etat = if b.stress < 1.0 && b.causes == 0 {
                eau::message("bete_calme", vec![])
            } else if b.causes == 0 {
                eau::message("bete_se_calme", vec![Text::literal(format!("{:.0}", b.stress))])
            } else {
                eau::message("bete_stressee", vec![Text::literal(format!("{:.0}", b.stress)), causes_en_mots(b.causes)])
            };
            let plage = if espece.cave {
                eau::message("bete_des_caves", vec![])
            } else {
                eau::message(
                    "bete_plage",
                    vec![
                        Text::literal(format!("{:.0}", espece.confort_bas)),
                        Text::literal(format!("{:.0}", espece.confort_haut)),
                        Text::literal(format!("{:.0}", espece.survie_bas)),
                        Text::literal(format!("{:.0}", espece.survie_haut)),
                    ],
                )
            };
            let grace = if elevage_en_grace() { Text::literal(" · ").append(eau::message("bete_en_grace", vec![])) } else { Text::literal("") };
            let _ = player.action_bar(host, etat.append(Text::literal(" · ")).append(plage).append(grace));
            true
        }
        Some(s) => {
            let objet = s.item().id(host);
            let Some(calendrier) = etat::calendrier() else { return false };
            let d = date_du_jour().0;
            let level = ent.level(host);
            let p = ent.block_position(host);
            let overworld = player.dimension(host).is_some_and(|d| d.to_string() == "minecraft:overworld");
            let elevage_ici = level.zip(p).is_some_and(|(l, p)| est_d_elevage(host, ent, l, p));
            // Seulement quand la faim d'hiver compte et qu'elle n'a pas déjà mangé : sinon le jeu
            // décide (reproduction, apprivoisement).
            if !elevage::nourriture_a_la_main(kind, &objet)
                || !elevage::faim_d_hiver(&espece, d.saison, true, overworld)
                || b.nourrie_jusqua > calendrier
            {
                return false;
            }
            if !player.is_creative(host).unwrap_or(false) {
                let _ = LivingRef::new(player.entity()).set_hand_item(host, mod_api::Hand::Main, s.clone().shrink(1));
            }
            b.nourrie_jusqua = calendrier.saturating_add(crate::domaine::reserves::REPAS);
            ecrire(host, &BETE, Holder::Entity(id), b);
            if !elevage_ici {
                let _ = ent.add_tag(host, ETIQUETTE_ELEVAGE);
            }
            let _ = ent.play_sound(host, "minecraft:entity.generic.eat", 0.8, 1.0);
            eau::dire(host, player, "bete_nourrie", vec![]);
            true
        }
        None => false,
    }
}

/// Les parents d'un petit deviennent des bêtes d'élevage (A1). Le petit n'est pas donné par le
/// jeu à ce moment : il le devient près de leur litière ou de leur râtelier, ou nourri.
pub fn parents_d_elevage(host: &mut dyn ServerHost, parent: u32, partenaire: u32) {
    for id in [parent, partenaire] {
        if let Some(e) = host.entity(id) {
            let _ = e.add_tag(host, ETIQUETTE_ELEVAGE);
        }
    }
}

/// Une naissance : refusée par le stress ou la saison.
/// Au-dessus de cette température, une étable suivie compte pour chauffée (comme le toit de
/// `sol::PIECE_CHAUFFEE`).
const ETABLE_CHAUFFEE: f32 = 0.0;

pub fn naissance_permise(host: &mut dyn ServerHost, parent: u32, kind: &str, joueur: Option<u128>) -> bool {
    let r = etat::reglages();
    if !r.modules.elevage || elevage::espece(kind).is_none() {
        return true;
    }
    let stress = lire(host, &BETE, Holder::Entity(parent))
        .map(|b| b.stress)
        .unwrap_or(0.0);
    // Un refus se dit à l'éleveur : sans cela, il croit à un défaut du jeu (G-E5).
    let refuser = |host: &mut dyn ServerHost, cle: &str| {
        if let Some(p) = joueur.and_then(|u| host.player(u)) {
            eau::dire(host, p, cle, vec![]);
        }
        false
    };
    if !elevage::effets(stress).reproduction {
        return refuser(host, "naissance_stress");
    }
    if !r.modules.saisons {
        return true;
    }
    let m = etat::monde();
    let (d, _) = date_et_meteo(&m, &r);
    // Une étable que la chaleur suit et qui tient au-dessus de 0 °C garde la moitié des naissances
    // d'hiver (contre-revue passe 5, P5-E-m1). Les saisons ne valent qu'à la surface : la pièce se
    // cherche dans le monde du dessus, où les étables sont suivies.
    let etable_chauffee = host
        .entity(parent)
        .and_then(|e| e.block_position(host))
        .and_then(|p| jeu_thermique::piece_suivie("minecraft:overworld", p))
        .is_some_and(|t| t > ETABLE_CHAUFFEE);
    let chance = elevage::reproduction_saison(kind, d.saison, etable_chauffee);
    let mut h = Hasard::new(m.game_time as u64 ^ ((parent as u64) << 20));
    if h.fraction() < chance {
        return true;
    }
    refuser(host, if d.saison == Saison::Hiver { "naissance_hiver" } else { "naissance_automne" })
}

// ---------------------------------------------------------------- outils pour d'autres modules

/// La date, la météo, les réglages et l'heure du moment : lus une fois, puis passés à chaque point
/// d'un balayage (revue S4 du lot « sol »).
pub struct Moment {
    pub reglages: Arc<Reglages>,
    pub date: Date,
    pub meteo: meteo::MeteoJour,
    /// Heure solaire, 0 à 24 (6 h au lever réel, 18 h au coucher réel).
    pub heure: f32,
    /// Le ciel du jour (force du soleil, poids des heures).
    pub ciel: crate::domaine::jour::CielDuJour,
}

pub fn moment() -> Moment {
    let reglages = etat::reglages();
    let m = etat::monde();
    let (date, meteo) = date_et_meteo(&m, &reglages);
    Moment { reglages, date, meteo, heure: crate::domaine::ambiance::ticks_vers_heure(m.day_time), ciel: m.ciel }
}

/// L'environnement d'un point (un bloc de culture, une neige) d'après le climat retenu de sa
/// colonne, au `Moment` donné. `None` quand le climat de la colonne n'est pas connu : le jeu décide
/// alors seul (pas de plaine inventée).
pub fn environnement_au(m: &Moment, dimension: &str, pos: [i32; 3], lumiere_ciel: i32, pluie: bool) -> Option<Environnement> {
    let c = lecture::climat_retenu(dimension, pos)?;
    // `pluie` : celle du jeu sur ce point ; sous les tropiques, celle des heures (une seule règle).
    let globale = meteo::Precipitation { pluie, orage: false };
    let horloge = m.ciel.heure_horloge_solaire(m.heure);
    let ici = meteo::pleut_ici(c.famille, &m.date, horloge, globale, lumiere_ciel >= 14, &m.reglages);
    let pluie = ici.pluie;
    Some(Environnement {
        precipitation_froide: climat::precipitation_de_biome_froid(pluie, c.t_vanilla),
        profil: c.profil,
        biome: c.biome,
        t_vanilla: c.t_vanilla,
        humidite: c.humidite,
        famille: c.famille,
        y: pos[1] as f64,
        heure: m.heure,
        ciel: m.ciel,
        ciel_visible: lumiere_ciel >= 14,
        sous_terre: lumiere_ciel == 0,
        profondeur: if lumiere_ciel == 0 { 1.0 } else { 0.0 },
        precipitation: pluie,
        orage: ici.orage,
    })
}

/// Saison du jour, pour la commande.
pub fn date_du_jour() -> (Date, meteo::MeteoJour, meteo::MeteoJour) {
    let r = etat::reglages();
    let m = etat::monde();
    let (d, mj) = date_et_meteo(&m, &r);
    (d, mj, m.meteo_demain)
}

/// Fixe le calendrier : rend l'ancien jour et le jour fixé (borné), ou rien s'il n'a pas changé.
/// Le décalage est écrit sur l'Overworld par `tick_niveau`, d'où que vienne la commande (G-F4).
pub fn fixer_jour(_host: &mut dyn ServerHost, jour_voulu: i64) -> Option<(i64, i64)> {
    let m = etat::monde();
    let ancien = m.jour();
    let jour = jour_voulu.clamp(0, etat::MAX_JOURS);
    let decalage = jour - m.day_time.div_euclid(24_000);
    if decalage == m.decalage_jours {
        return None;
    }
    {
        let mut g = etat::verrou(&PARTAGE.monde);
        g.decalage_jours = decalage;
        g.jour_meteo = i64::MIN;
        g.decalage_en_attente = Some(decalage);
    }
    Some((ancien, jour))
}

/// Le serveur s'arrête : les tables de ce monde partent (G-F3).
pub fn oublier_le_monde() {
    use std::sync::atomic::Ordering::Relaxed;
    regeneration_coupee().clear();
    etat::verrou(&REGENERATION_RALENTIE).clear();
    etat::verrou(&ERREURS_DITES).clear();
    // Rien du monde quitté ne passe au suivant (contre-revue passe 5, SOL-M3, P5-E-M3, JOUR-M2) :
    // attentes d'arrivée, nuit annoncée, aubes des joueurs, changement de climat en attente,
    // compteurs de `/survie elevage` et du tic des bêtes.
    etat::verrou(&ARRIVEES).clear();
    etat::verrou(&AUBES).clear();
    *etat::verrou(&NUIT) = None;
    etat::verrou(&CLIMAT).1 = None;
    APPARITIONS.0.store(0, Relaxed);
    APPARITIONS.1.store(0, Relaxed);
    APPARITIONS.2.store(0, Relaxed);
    APPARITIONS.3.store(i64::MAX, Relaxed);
    TICK_BETES.store(i64::MIN, Relaxed);
    BETES_CE_TICK.store(0, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Revue « frigo » : un rangement qu'aucune zone ne suit prend le climat du lieu, lu seulement
    /// dans ce cas ; illisible, rien.
    #[test]
    fn un_rangement_non_suivi_prend_le_climat_du_lieu() {
        let dim = "essai:stockage-non-suivi";
        assert_eq!(
            stockage_suivi_ou_lieu(dim, [5, 64, 5], || Some(12.0)),
            Some(12.0)
        );
        assert_eq!(stockage_suivi_ou_lieu(dim, [5, 64, 5], || None), None);
    }

    /// Revue E5 : l'hiver s'annonce trois jours avant et à son premier jour, s'il gèle ici.
    #[test]
    fn l_hiver_s_annonce_trois_jours_avant_et_le_premier_jour() {
        let d = |jour: i64| crate::domaine::saisons::date(jour, 0.5, 28);
        assert_eq!(annonce_de_l_hiver(&d(81), -11.0, true), Some("hiver_bientot"));
        assert_eq!(annonce_de_l_hiver(&d(84), -11.0, true), Some("hiver_arrive"));
        assert_eq!(annonce_de_l_hiver(&d(84 + 112), -11.0, true), Some("hiver_arrive"), "chaque année");
        assert_eq!(annonce_de_l_hiver(&d(82), -11.0, true), None);
        assert_eq!(annonce_de_l_hiver(&d(84), 8.0, true), None, "pas d'annonce sous les tropiques");
        assert_eq!(annonce_de_l_hiver(&d(84), f32::NAN, true), None);
        assert_eq!(annonce_de_l_hiver(&d(84), -11.0, false), None, "saisons coupées");
        // Saisons de deux jours : seulement le premier jour.
        let court = |jour: i64| crate::domaine::saisons::date(jour, 0.5, 2);
        assert_eq!(annonce_de_l_hiver(&court(6), -11.0, true), Some("hiver_arrive"));
        assert_eq!((0..8).filter(|&j| annonce_de_l_hiver(&court(j), -11.0, true).is_some()).count(), 1);
        // Le cœur de l'hiver de l'année du jour.
        assert_eq!(coeur_de_l_hiver(&d(10)), 98);
        assert_eq!(coeur_de_l_hiver(&d(112 + 3)), 112 + 98);
        assert_eq!(coeur_de_l_hiver(&court(0)), 7);
    }

    #[test]
    fn l_attente_d_arrivee_dure_cent_tics() {
        let uuid = 0xA221_7EE5_u128;
        assert!(!en_arrivee(uuid));
        arrivee(uuid);
        for _ in 0..ATTENTE_D_ARRIVEE - 1 {
            avancer_l_arrivee(uuid);
        }
        assert!(en_arrivee(uuid));
        avancer_l_arrivee(uuid);
        assert!(!en_arrivee(uuid));
        // Un départ pendant l'attente l'efface.
        arrivee(uuid);
        depart(uuid);
        assert!(!en_arrivee(uuid));
    }

    #[test]
    fn un_etat_identique_ne_se_reecrit_pas_meme_avec_un_air_interieur_absent() {
        let Some(codec) = &JOUEUR.codec else { panic!("JOUEUR a un codec") };
        let a = EtatJoueur { t_interieur: f32::NAN, ..EtatJoueur::default() };
        assert!(meme_forme(codec, &a, &a.clone()));
        let b = EtatJoueur { t_corps: a.t_corps + 0.01, ..a.clone() };
        assert!(!meme_forme(codec, &a, &b));
    }

    #[test]
    fn le_calendrier_ne_change_l_etat_que_s_il_change() {
        let mut e = etat::EtatJoueur::default();
        let mj = meteo::MeteoJour { vague: -3.0, ..meteo::MeteoJour::default() };
        let au_jour = |jour: i64| {
            let mut m = ContexteMonde { day_time: jour * 24_000 + 100, ..ContexteMonde::default() };
            m.caler_ciel(&Reglages::default());
            m
        };
        assert!(caler_calendrier(&mut e, &au_jour(74), &mj, 12.0));
        assert_eq!((e.jour, e.ciel, e.vent, e.vague), (74, mj.ciel.code(), 12.0, -3.0));
        // Le réglage du ciel du serveur part avec (D5).
        assert!(e.jour_actif && e.amplitude_jour == 100 && e.jours_par_saison == 28 && e.decalage == 0);
        assert!(!caler_calendrier(&mut e, &au_jour(74), &mj, 12.0));
        assert!(caler_calendrier(&mut e, &au_jour(75), &mj, 12.0));
        assert!(caler_calendrier(&mut e, &au_jour(75), &mj, 13.0));
        let t_corps = e.t_corps;
        caler_calendrier(&mut e, &au_jour(76), &mj, 13.0);
        assert_eq!(e.t_corps, t_corps);
        let mut decale = au_jour(76);
        decale.decalage_jours = 3;
        assert!(caler_calendrier(&mut e, &decale, &mj, 13.0));
        assert_eq!((e.jour, e.decalage), (79, 3));
    }

    #[test]
    fn chaque_domaine_garde_son_conseil_et_la_barre_dit_le_plus_grave() {
        let r = Reglages::default();
        let mut e = EtatJoueur { t_corps: 36.0, ..EtatJoueur::default() };
        e.soif.niveau = 5.0;
        e.nutrition.jauges = [70.0, 10.0, 70.0, 70.0];
        let corps = e.etat_corps(&r);
        assert_eq!(corps, EtatCorps::Frissons);
        assert_eq!(conseil_corps(&e, corps, &r), Some(Avertissement::Frissons));
        assert_eq!(conseil_eau(&e, &r), Some(Avertissement::Soif));
        assert_eq!(conseils_nutrition(&e, &r), vec![Avertissement::Proteines]);
        // La soif passe avant les frissons dans la barre d'action.
        assert_eq!(avertissement(&e, corps, &r), Avertissement::Soif);
        e.soif.niveau = 0.0;
        assert_eq!(avertissement(&e, corps, &r), Avertissement::Deshydratation);
        // Les codes gardés en mémoire ne changent pas d'un avertissement à l'autre.
        assert_eq!(Avertissement::Soif.code(), 6);
        assert_eq!(Avertissement::Aucun.code(), 0);
        // Chaque conseil a son constat et son remède, en français et en anglais, et se termine
        // par un point ; la barre d'action dit le texte entier.
        let (fr, en) = (crate::jeu::langue::essais::francais(), crate::jeu::langue::essais::anglais());
        for a in Avertissement::PRIORITE {
            let (constat, remede) = a.cles().unwrap();
            for c in [constat, remede] {
                assert!(crate::jeu::langue::CLES_CLIENT.contains(&c), "{c}");
            }
            for l in [&fr, &en] {
                assert!(a.texte(l).ends_with('.') && a.remede(l).ends_with('.'), "{a:?}");
            }
        }
        assert_eq!(Avertissement::Aucun.cles(), None);
        assert!(Avertissement::Aucun.message().is_none());
        let barre = crate::jeu::langue::essais::rendre(&Avertissement::Soif.message().unwrap(), &crate::jeu::langue::essais::table("en_us"));
        assert_eq!(barre, "You are thirsty: you can no longer sprint. Drink.");
        assert_eq!(Avertissement::Soif.texte(&en), barre);
        assert_eq!(Avertissement::Soif.texte(&fr), "Vous avez soif\u{a0}: vous ne pouvez plus courir. Buvez.");
    }

    #[test]
    fn les_remedes_nourrissent_le_groupe_qui_manque() {
        // « pain ou pommes de terre », « viande ou poisson », « viande, poisson ou laitage ».
        let donne = |id: &str, g: usize| nutrition::apport(id).is_some_and(|a| a[g] > 0.0);
        assert!(donne("minecraft:bread", 0) && donne("minecraft:baked_potato", 0));
        assert!(donne("minecraft:cooked_beef", 1) && donne("minecraft:cooked_cod", 1));
        assert!(donne("minecraft:cooked_beef", 3) && donne("minecraft:cooked_salmon", 3));
        assert!(donne("minecraft:milk_bucket", 3));
        assert_eq!(nutrition::apport("minecraft:egg"), None, "les œufs ne se mangent pas");
    }

    #[test]
    fn pas_plus_de_vingt_betes_par_tick() {
        let passees = (0..50).filter(|_| place_pour_une_bete(123_456)).count();
        assert_eq!(passees as u32, BETES_PAR_TICK, "G-C10");
        assert!(place_pour_une_bete(123_457), "le tick suivant repart de zéro");
    }
}
