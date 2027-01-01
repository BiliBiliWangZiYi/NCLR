//! Le vent qui pousse (lot « vent ») : l'adaptateur de `domaine::vent`.
//!
//! - Le serveur, chaque seconde et pour chaque joueur, lit le lieu (biome, pluie et orage par
//!   `lecture::climat`, `lecture::environnement` et `climat::temps_du_lieu`, son vent par
//!   `meteo::vent` : les mêmes règles que l'air et le ressenti), en tire la force et le cap du vent
//!   et les envoie au client (`etat::VENT`). Il annonce au joueur le vent qui se lève.
//! - Le client pousse son joueur à chaque tic, comme le jeu le fait d'un tapis roulant :
//!   `set_local_player_velocity`, sans paquet, depuis `player_tick_pre`. Il ajoute les rafales,
//!   coupe le vent sous un toit ou derrière un mur (carte `MOTION_BLOCKING`), et le montre : un
//!   souffle et une bouffée de poussière avant la montée et avant chaque rafale, de la poussière
//!   qui file tant qu'il pousse. Jamais de poussée sans ces signes (`vent::SENSIBLE`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, Heightmap, Holder, PlayerRef, ServerHost, SoundPlay, SoundSource, Text};

use crate::domaine::saisons::date_effective;
use crate::domaine::vent::{self, Niveau, VentJoueur};
use crate::domaine::meteo;
use crate::jeu::etat::{self, VENT};
use crate::jeu::{eau, lecture, serveur};

/// La hauteur des pieds, en bloc : arrondie, pour qu'un joueur sur un chemin, une terre labourée ou
/// une dalle (pieds à y,94 ou y,5) compte le bloc au-dessus, celui où il se tient (revue F2).
fn bloc_des_pieds(y: f64) -> i32 {
    (y + 0.5).floor() as i32
}

// ---------------------------------------------------------------- serveur

/// Hook `player_tick_post`, une fois par seconde : le vent chez le joueur, envoyé à son client.
pub fn seconde(host: &mut dyn ServerHost, player: PlayerRef) {
    let hors = !a_la_surface_du_monde(host, player);
    let (v, de_tempete) = du_joueur(host, player).map(|(v, t)| (vent::arrondi(v), t)).unwrap_or_default();
    let uuid = player.uuid();
    // À cheval ou en bateau, le client ne le sait pas (`is_passenger` rend `None` chez lui, essai
    // en jeu du 17/12) : le serveur, qui le sait, envoie un vent sans force.
    let en_selle = player.entity().is_passenger(host).unwrap_or(false);
    let v = if en_selle { VentJoueur { force: 0.0, en_selle, ..v } } else { v };
    // En créatif ou en selle, rien ne le pousse : on ne lui annonce pas que la tempête le pousse
    // (revue F4, E5 ; le client écarte aussi la nage, l'échelle, les élytres).
    let a_pied = !player.is_creative(host).unwrap_or(false) && !en_selle;
    annoncer(host, player, uuid, &v, a_pied, hors);
    blesser(host, player, uuid, de_tempete, v.cap);
    serveur::ecrire_si_change(host, &VENT, Holder::Player(uuid), v);
}

/// Le type de dégâts de la tempête : l'armure le réduit, il ne repousse pas.
pub const TEMPETE: &str = "realistic_survival:tempete";

/// Par joueur : les dégâts de tempête en réserve, le tic où il a été prévenu de se mettre à l'abri,
/// celui de son dernier compte, et s'il a déjà lu l'avis dans la discussion.
#[derive(Clone, Copy)]
struct Blessure {
    reserve: f32,
    avis: i64,
    compte: i64,
    lu: bool,
}

static BLESSURES: Mutex<Option<HashMap<u128, Blessure>>> = Mutex::new(None);

/// Entre deux avis « mettez-vous à l'abri », tant qu'il reste à découvert : 10 s (l'avis reste
/// quelques secondes au-dessus de la barre d'objets).
const ENTRE_AVIS_BLESSURE: i64 = 200;

/// Une fois par seconde : la tempête blesse le joueur à découvert de 150 à 200 km/h (Kolann :
/// « entre 150 et 200 il faudrai prendre des dégat »), à pied, en selle ou en bateau, en survie ou en
/// aventure. Un toit, des arbres ou un mur au vent l'en protègent (même règle que la poussée) ;
/// accroupi, il en prend la moitié ; l'armure les réduit.
fn blesser(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, de_tempete: f32, cap: f32) {
    // Grâce d'arrivée (5 s à la connexion, comme `serveur::tick_joueur`, contre-revue V-m1).
    if serveur::en_arrivee(uuid) {
        return;
    }
    let r = etat::reglages();
    let entite = player.entity();
    // Un joueur mort ne compte plus et n'est plus prévenu (revue F7).
    let Some(vivant) = host.living(entite) else { return };
    if !vivant.health(host).is_some_and(|h| h > 0.0) {
        return;
    }
    // Endormi, il n'est ni poussé ni blessé : la tempête ne réveille pas toute la nuit (revue C5).
    let expose = de_tempete >= vent::BLESSE_DES_KMH
        && !player.is_creative(host).unwrap_or(true)
        && !player.is_spectator(host).unwrap_or(true)
        && !vivant.is_sleeping(host).unwrap_or(false)
        && expose_au_vent(host, player, cap);
    let accroupi = entite.is_crouching(host).unwrap_or(false);
    let par_seconde = if expose { vent::degats_par_seconde(de_tempete, accroupi) } else { 0.0 };
    let maintenant = etat::game_time();
    let (du, avis) = {
        let mut g = BLESSURES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        let b = m.get(&uuid).copied().unwrap_or(Blessure { reserve: 0.0, avis: i64::MIN, compte: i64::MIN, lu: false });
        // `arrivee` refait la seconde du joueur qui arrive : une seule seconde de dégâts (revue F9).
        if maintenant.saturating_sub(b.compte) < 20 {
            return;
        }
        let (reserve, du) = vent::reserve_de_degats(b.reserve, par_seconde);
        // Prévenu dès qu'il est en danger, avant le premier coup, puis toutes les 10 s ; la première
        // fois dans la discussion, à relire (revue E7).
        let prevenir = par_seconde > 0.0 && maintenant.saturating_sub(b.avis) >= ENTRE_AVIS_BLESSURE;
        let avis = prevenir.then_some(!b.lu);
        m.insert(
            uuid,
            Blessure {
                reserve,
                avis: if prevenir { maintenant } else { b.avis },
                compte: maintenant,
                lu: b.lu || prevenir,
            },
        );
        (du, avis)
    };
    match avis {
        Some(true) => eau::ecrire(host, player, "vent_blesse", vec![]),
        Some(false) => eau::dire(host, player, "vent_blesse", vec![]),
        None => {}
    }
    if du > 0.0 {
        let type_d = if serveur::type_degats_existe(host, TEMPETE) {
            TEMPETE
        } else {
            // Pack de données absent : `minecraft:cactus` respecte l'armure (hors `bypasses_armor`),
            // sans recul (`no_knockback`) et sans bouclier (`bypasses_shield`), même profil que `tempete`.
            "minecraft:cactus"
        };
        serveur::degats(host, vivant, type_d, du, &r);
    }
}

/// Le joueur est à découvert face au vent, côté serveur : la même règle que la poussée chez le client
/// (`vent::a_decouvert`), lue sur la carte `MOTION_BLOCKING` du monde.
fn expose_au_vent(host: &mut dyn ServerHost, player: PlayerRef, cap: f32) -> bool {
    // En selle ou en bateau, la hauteur est celle de la monture : un mur de deux blocs abrite le
    // cavalier comme le marcheur (revue F8).
    let entite = player.entity();
    let Some(position) = entite.vehicle(host).and_then(|v| v.position(host)).or_else(|| entite.position(host)) else {
        return false;
    };
    if position.iter().any(|c| !c.is_finite()) {
        return false;
    }
    let colonnes = vent::colonnes_au_vent(position, cap);
    match host.surface_heights(lecture::OVERWORLD, &colonnes, Heightmap::MotionBlocking) {
        Ok(h) => vent::a_decouvert(bloc_des_pieds(position[1]), &h),
        Err(_) => false,
    }
}

/// Hook `player_tick_post`, à chaque tic : un joueur qui vient d'arriver reçoit tout de suite le
/// vent du lieu, sans attendre sa seconde ; la pièce jointe sauvée avec lui (un vent de tempête au
/// départ) ne le pousse pas jusqu'à une seconde à la reconnexion (revue F8).
///
/// De même pour un joueur qui revient au vent du mod (fin du mode spectateur, retour du Nether) :
/// `/survie meteo` disait « calme, 0 km/h » jusqu'à la seconde suivante (essai en jeu du 17/12).
pub fn arrivee(host: &mut dyn ServerHost, player: PlayerRef) {
    let a = ANNONCES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&player.uuid()).copied());
    // Vent coupé : rien à recalculer, pas même la dimension (revue C3 de la troisième passe).
    if !etat::reglages().vent_souffle() {
        return;
    }
    match a {
        None => seconde(host, player),
        Some(a) if a.hors && a_la_surface_du_monde(host, player) => seconde(host, player),
        _ => {}
    }
}

/// Le joueur est-il là où le vent du mod souffle : le monde principal, hors spectateur, vent allumé ?
fn a_la_surface_du_monde(host: &dyn mod_api::Host, player: PlayerRef) -> bool {
    let r = etat::reglages();
    r.vent_souffle()
        && !player.is_spectator(host).unwrap_or(false)
        && player.dimension(host).is_some_and(|d| d.to_string() == lecture::OVERWORLD)
}

/// Le vent chez le joueur, et le vent de la tempête au lieu en km/h ; `None` : aucun (vent coupé,
/// spectateur, hors du monde principal).
fn du_joueur(host: &mut dyn ServerHost, player: PlayerRef) -> Option<(VentJoueur, f32)> {
    if !a_la_surface_du_monde(host, player) {
        return None;
    }
    let r = etat::reglages();
    let level = player.level(host)?;
    let position = player.entity().position(host)?;
    if position.iter().any(|c| !c.is_finite()) {
        return None;
    }
    let pieds = [position[0].floor() as i32, bloc_des_pieds(position[1]), position[2].floor() as i32];
    // Le biome au bloc près (une côte rocheuse est étroite) : 5 lectures de biome par seconde.
    let lieu = lecture::climat(host, level, pieds)?;
    let m = etat::monde();
    let (d, meteo_jour) = serveur::date_et_meteo(&m, &r);
    let day_time = level.day_time(host).unwrap_or(m.day_time);
    let heure = crate::domaine::ambiance::ticks_vers_heure(day_time);
    let env = lecture::environnement(host, level, pieds, heure, m.ciel, &lieu, &d, &r);
    // Le vent du jour au lieu (`meteo::vent`), et celui de la tempête du jour
    // s'il y en a une, selon le biome et l'altitude : le plus fort des deux.
    let ordinaire = meteo::vent(&meteo_jour, m.fraction_jour(), position[1]);
    // Seul le vent de tempête pousse (revue F3) : le vent du jour, même porté au seuil en altitude,
    // ne compte que pour le km/h affiché.
    let de_tempete = tempete_au_lieu(&m, &d, &meteo_jour, &env.biome, env.sous_terre, position[1], &r);
    let kmh = if env.sous_terre { 0.0 } else { ordinaire.max(de_tempete) };
    let force = vent::force(de_tempete, &r);
    let filet = vent::filet(de_tempete, &r);
    let demain = date_effective(d.jour.saturating_add(1), 0.0, d.jours_par_saison, r.modules.saisons);
    let cap = vent::cap(
        vent::cap_du_jour(d.saison, &meteo_jour),
        vent::cap_du_jour(demain.saison, &m.meteo_demain),
        m.fraction_jour(),
    );
    let v = VentJoueur { force, kmh, cap, abri: !env.ciel_visible, graine: vent::graine_des_rafales(m.graine), en_selle: false, filet };
    Some((v, if env.sous_terre { 0.0 } else { de_tempete }))
}

/// Le vent de la tempête au lieu, en km/h : celui de la tempête du jour (ou d'un opérateur) selon le
/// biome et l'altitude (`vent::vent_de_tempete_au_lieu` : rien en forêt dense). C'est lui qui pousse,
/// et il compte aussi dans le froid ressenti (quatrième passe, Kolann : « tempête dans le froid
/// ressenti »). 0 sous terre, vent coupé ou module Météo éteint.
pub fn tempete_au_lieu(
    m: &etat::ContexteMonde,
    d: &crate::domaine::saisons::Date,
    meteo_jour: &meteo::MeteoJour,
    biome: &str,
    sous_terre: bool,
    y: f64,
    r: &crate::domaine::reglages::Reglages,
) -> f32 {
    if sous_terre || !r.vent_souffle() {
        return 0.0;
    }
    let tempete = match forcee() {
        Some((kmh, _)) => kmh,
        None => tempete_d_aujourd_hui(m, d, meteo_jour)
            .map(|t| vent::vent_de_tempete(&t, m.fraction_jour()))
            .unwrap_or(0.0),
    };
    vent::vent_de_tempete_au_lieu(tempete, biome, y, r.altitude_mer)
}

/// La tempête du jour, tirée sur le jour du calendrier et non sur la date des saisons, figée quand
/// le module Saisons est coupé (revue F1) ; la saison ne règle que sa fréquence.
fn tempete_d_aujourd_hui(
    m: &etat::ContexteMonde,
    d: &crate::domaine::saisons::Date,
    meteo_jour: &meteo::MeteoJour,
) -> Option<vent::Tempete> {
    vent::tempete_du_jour(m.graine, m.jour(), d.saison, meteo_jour)
}

/// La tempête déclenchée par un opérateur (`/survie tempete <km/h>`, pour les essais) : son vent et
/// le tic où elle cesse. Elle remplace celle du jour, partout dans le monde principal.
static FORCEE: Mutex<Option<(f32, i64)>> = Mutex::new(None);

/// Durée d'une tempête déclenchée : 10 minutes de temps de jeu (sous `/tick freeze`, elle attend que
/// le temps reparte, revue C3).
pub const DUREE_FORCEE: i64 = 10 * 60 * 20;

/// Déclenche une tempête de `kmh` (borné à 200 km/h) pour 10 minutes ; 0 l'arrête. Rend le vent
/// de la tempête déclenchée qui était en cours (`None` : aucune) et le vent retenu.
pub fn forcer(kmh: f32) -> (Option<f32>, f32) {
    let avant = forcee().map(|(k, _)| k);
    let kmh = if kmh.is_finite() { kmh.clamp(0.0, vent::TEMPETE_MAX_KMH) } else { 0.0 };
    *FORCEE.lock().unwrap_or_else(|e| e.into_inner()) =
        (kmh > 0.0).then(|| (kmh, etat::game_time().saturating_add(DUREE_FORCEE)));
    (avant, kmh)
}

/// La tempête déclenchée en cours : son vent et les tics qui lui restent.
fn forcee() -> Option<(f32, i64)> {
    let mut g = FORCEE.lock().unwrap_or_else(|e| e.into_inner());
    let reste = g.map(|(_, fin)| fin.saturating_sub(etat::game_time()));
    match (*g, reste) {
        (Some((kmh, _)), Some(r)) if r > 0 => Some((kmh, r)),
        _ => {
            if g.is_some() {
                // La fin de la tempête d'essai, au journal (revue E6).
                serveur::journal("tempête de vent d'essai terminée : le vent du jour reprend");
            }
            *g = None;
            None
        }
    }
}

/// Entre deux annonces « le vent se lève » au même joueur : 5 minutes.
const ENTRE_ANNONCES: i64 = 5 * 60 * 20;

/// Par joueur : tic de la dernière annonce, le vent poussait-il à découvert la seconde d'avant, et
/// la présentation (dans la discussion) a-t-elle été faite.
#[derive(Clone, Copy)]
struct Annonce {
    derniere: i64,
    poussait: bool,
    presente: bool,
    /// À la dernière seconde, le joueur était hors du vent du mod (spectateur, autre dimension).
    hors: bool,
}

static ANNONCES: Mutex<Option<HashMap<u128, Annonce>>> = Mutex::new(None);

/// Le vent se met à pousser un joueur à découvert (au seuil où la poussée commence, revue E1) : la
/// première fois, une ligne dans la discussion, à relire ; ensuite au-dessus de la barre d'objets,
/// au plus toutes les 5 minutes. Un joueur qui sort de son abri dans le vent est prévenu (E2).
fn annoncer(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, v: &VentJoueur, a_pied: bool, hors: bool) {
    let pousse = vent::force_qui_pousse(v.force) > 0.0 && !v.abri && a_pied;
    let maintenant = etat::game_time();
    let dire = {
        let mut g = ANNONCES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        let a = m.get(&uuid).copied().unwrap_or(Annonce { derniere: i64::MIN, poussait: false, presente: false, hors });
        let dire = pousse && !a.poussait && maintenant.saturating_sub(a.derniere) >= ENTRE_ANNONCES;
        let presentation = dire && !a.presente;
        // La tempête retombe sous le seuil (pas un abri trouvé) : dit une fois (revue E6).
        let tombe = a.poussait && a_pied && vent::force_qui_pousse(v.force) <= 0.0;
        m.insert(
            uuid,
            Annonce {
                derniere: if dire { maintenant } else { a.derniere },
                poussait: pousse,
                presente: a.presente || dire,
                hors,
            },
        );
        match (dire, presentation, tombe) {
            (true, true, _) => Some("vent_presente"),
            (true, false, _) => Some("vent_forcit"),
            (false, _, true) => Some("vent_tombe"),
            _ => None,
        }
    };
    match dire {
        Some(cle @ "vent_presente") => eau::ecrire(host, player, cle, vec![direction_du_vent(v.cap)]),
        Some(cle @ "vent_tombe") => eau::dire(host, player, cle, vec![]),
        Some(cle) => eau::dire(host, player, cle, vec![direction_du_vent(v.cap)]),
        None => {}
    }
}

/// Un joueur part : on oublie ses annonces et ses blessures.
pub fn oublier(uuid: u128) {
    if let Some(m) = ANNONCES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&uuid);
    }
    if let Some(m) = BLESSURES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&uuid);
    }
}

/// Le monde s'arrête : l'horloge d'un autre monde repart de zéro (revue S2).
pub fn oublier_le_monde() {
    *ANNONCES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *BLESSURES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *FORCEE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// « d'ouest », « du nord-est »… traduit.
fn direction_du_vent(cap: f32) -> Text {
    eau::message(&format!("vent_de_{}", vent::rose(cap)), vec![])
}

/// La ligne du vent de `/survie meteo` : « Vent ici : fort, d'ouest, en rafales ; il pousse à
/// découvert. » `None` sans vent du mod (coupé, module Météo éteint), hors du monde principal ou en
/// spectateur (revue E7, F8).
pub fn ligne_meteo(host: &mut dyn ServerHost, player: PlayerRef) -> Option<Text> {
    if !a_la_surface_du_monde(host, player) {
        return None;
    }
    let v = serveur::lire(host, &VENT, Holder::Player(player.uuid()))?;
    let pousse = vent::force_qui_pousse(v.force) > 0.0;
    // Au-delà de 150 km/h, la tempête blesse aussi à découvert (revues E3, E4, E5, contre-revue V-m2).
    let blesse = v.kmh >= vent::BLESSE_DES_KMH;
    let niveau = eau::message(Niveau::de(v.kmh).cle(), vec![]);
    let kmh = Text::literal(format!("{:.0}", v.kmh.max(0.0)));
    let direction = direction_du_vent(v.cap);
    if blesse {
        let cle = if v.abri { "vent_ici_blesse_abri" } else { "vent_ici_blesse" };
        return Some(eau::message(cle, vec![niveau, kmh, direction]));
    }
    Some(match (pousse, v.abri) {
        // Monté, il n'est pas poussé parce qu'il monte, pas parce que le vent est faible ; par vent
        // faible ou à couvert, les lignes ordinaires (revue E4 de la troisième passe).
        _ if v.en_selle && !v.abri && v.kmh >= vent::SEUIL_KMH => eau::message("vent_en_selle", vec![niveau, kmh, direction]),
        (true, false) => eau::message("vent_ici", vec![niveau, kmh, direction]),
        (true, true) => eau::message("vent_ici_abri", vec![niveau, kmh, direction]),
        // À couvert, le vent du dehors reste dit (revue E8 : « aucun » était faux).
        (false, true) => eau::message("vent_couvert", vec![niveau, kmh, direction]),
        // Assez de vent pour pousser, mais le réglage `[vent] force` (ou la difficulté) le laisse
        // sous le seuil : ne pas dire « à partir de 90 km/h » (revue F7, E3).
        (false, false) if v.kmh >= vent::SEUIL_KMH => eau::message("vent_trop_faible", vec![niveau, kmh, direction]),
        // Par vent calme ou faible, la règle des 90 km/h n'est que du bruit (revue E9).
        (false, false) if matches!(Niveau::de(v.kmh), Niveau::Nul | Niveau::Faible) => eau::message("vent_ici_leger", vec![niveau, kmh, direction]),
        (false, false) => eau::message("vent_sans_poussee", vec![niveau, kmh, direction]),
    })
}

/// La tempête de vent du jour, pour `/survie meteo` : « Tempête de vent aujourd'hui de 14 h 00 à
/// 18 h 30, jusqu'à 130 km/h à découvert. » `None` sans tempête, une fois passée, ou sans vent du
/// mod. Elle prévient avant qu'il pousse (pas de chute sans signe).
pub fn ligne_tempete(host: &mut dyn ServerHost, player: PlayerRef) -> Option<Text> {
    if !a_la_surface_du_monde(host, player) {
        return None;
    }
    if let Some((kmh, reste)) = forcee() {
        let minutes = Text::literal(format!("{}", (reste + 1199) / 1200));
        return Some(eau::message("vent_tempete_forcee", vec![Text::literal(format!("{kmh:.0}")), minutes]));
    }
    let r = etat::reglages();
    let m = etat::monde();
    let (d, meteo_jour) = serveur::date_et_meteo(&m, &r);
    let t = tempete_d_aujourd_hui(&m, &d, &meteo_jour)?;
    let maintenant = m.fraction_jour();
    if maintenant >= t.fin {
        return None;
    }
    // L'heure de l'horloge du mod (lever selon la saison et la latitude), celle de `/survie jour`
    // (revue F2), et non l'heure fixe du jeu de base (6 h au tic 0).
    let ciel = m.ciel_du_jour();
    let heure = |f: f32| crate::jeu::jour::heure_texte_traduit(ciel.heure_horloge((f * 24_000.0) as i64));
    let pic = Text::literal(format!("{:.0}", t.pic));
    Some(if maintenant > t.debut {
        eau::message("vent_tempete_en_cours", vec![heure(t.fin), pic])
    } else {
        eau::message("vent_tempete_prevue", vec![heure(t.debut), heure(t.fin), pic])
    })
}

// ---------------------------------------------------------------- client

/// La poussière que soulève le vent : une traînée (`minecraft:trail`, celle du grincheux), qui vole
/// d'un point à un autre dans la couleur qu'on lui donne, demandée au chargement (quatrième passe :
/// la cendre grise des deltas ne se voyait pas).
static POUSSIERE: std::sync::OnceLock<mod_api::ParticleKey> = std::sync::OnceLock::new();

pub fn retenir_poussiere(cle: mod_api::ParticleKey) {
    let _ = POUSSIERE.set(cle);
}

/// La teinte du sol sous le joueur local, relue une fois par seconde (`vent::teinte_du_sol`).
static TEINTE: Mutex<(Option<i64>, u32)> = Mutex::new((None, vent::TEINTE_PAR_DEFAUT));

/// La teinte lue au tic `lue` vaut encore au tic `tic` : moins d'une seconde plus tard (essai en
/// jeu : un écart calculé en `wrapping_sub` depuis `i64::MIN` gardait la teinte par défaut pour
/// toujours).
fn teinte_a_jour(tic: i64, lue: Option<i64>) -> bool {
    lue.is_some_and(|lue| (0..20).contains(&tic.saturating_sub(lue)))
}

/// La teinte de la poussière là où se tient le joueur : le bloc du dessus de sa colonne (neige,
/// sable…), ou, si c'est une plante ou un feuillage, le sol qui la porte.
fn teinte_ici(host: &dyn ClientHost, p: [f64; 3], tic: i64) -> u32 {
    let mut g = TEINTE.lock().unwrap_or_else(|e| e.into_inner());
    if teinte_a_jour(tic, g.0) {
        return g.1;
    }
    let colonne = [(p[0].floor() as i32, p[2].floor() as i32)];
    let meta = mod_api::HostBlockStates::block_states(host);
    let lire = |carte| {
        host.client_surface_columns(&colonne, carte)
            .ok()
            .and_then(|v| v.into_iter().next().flatten())
            .and_then(|c| meta.map_color(c.block))
    };
    // La surface (neige mince comprise), puis, sous une plante ou une feuille, le premier bloc qui
    // arrête le mouvement.
    let teinte = match lire(Heightmap::WorldSurface) {
        Some(c) if vent::est_vegetation(c) => {
            lire(Heightmap::MotionBlocking).and_then(vent::teinte_du_sol).or(vent::teinte_du_sol(c))
        }
        Some(c) => vent::teinte_du_sol(c),
        None => None,
    };
    *g = (Some(tic), teinte.unwrap_or(vent::TEINTE_PAR_DEFAUT));
    g.1
}

/// Le souffle qui annonce une rafale ou la montée du vent : le tourbillon du breeze, un son court
/// de vent (revue E5 : le vol en élytres boucle et dit « vol »).
const SOUFFLE: &str = "minecraft:entity.breeze.whirl";
/// Entre deux annonces de montée : 10 s, même en passant d'un abri à l'autre (revue S7).
const ENTRE_MONTEES: i64 = 200;

/// Ce que le client retient d'un tic à l'autre.
#[derive(Clone, Copy, Debug)]
struct Senti {
    /// Force sentie, lissée (`vent::lisser`).
    force: f32,
    /// Tic de la dernière annonce de montée, et du dernier signe de rafale : un temps figé
    /// (`/tick freeze`) ne les rejoue pas à chaque tic (revue S1).
    montee: i64,
    rafale: i64,
}

const CALME: Senti = Senti { force: 0.0, montee: i64::MIN, rafale: i64::MIN };

static SENTI: Mutex<Senti> = Mutex::new(CALME);

/// Le client quitte le monde : plus rien de senti (revue S6, F4).
pub fn oublier_client() {
    *SENTI.lock().unwrap_or_else(|e| e.into_inner()) = CALME;
    *RECU.lock().unwrap_or_else(|e| e.into_inner()) = VentJoueur::default();
    *TEINTE.lock().unwrap_or_else(|e| e.into_inner()) = (None, vent::TEINTE_PAR_DEFAUT);
}

/// Coupe la poussée tout de suite : abri, vol, nage, monture, vent tombé (revue F3, F4).
fn couper() {
    SENTI.lock().unwrap_or_else(|e| e.into_inner()).force = 0.0;
}

/// Le vent que le HUD affiche : celui du jour (`vent_du_jour`), ou celui de la tempête que le
/// serveur envoie au joueur local s'il est plus fort.
pub fn vent_du_hud(vent_du_jour: f32) -> f32 {
    let recu = *RECU.lock().unwrap_or_else(|e| e.into_inner());
    vent::vent_affiche(vent_du_jour, &recu)
}

/// Le dernier vent reçu par le joueur local, retenu à chaque tic pour le HUD (qui ne peut pas lire
/// les pièces jointes : il n'a pas l'hôte en écriture).
static RECU: Mutex<VentJoueur> =
    Mutex::new(VentJoueur { force: 0.0, kmh: 0.0, cap: 0.0, abri: false, graine: 0, en_selle: false, filet: 0.0 });

/// Hook `player_tick_pre`, côté client, pour le joueur local seulement : la poussée du tic.
pub fn tic_client(host: &mut dyn ClientHost, player: PlayerRef) {
    let Some(local) = host.local_player() else {
        // Plus de joueur local (chargement, mort) : le HUD ne garde pas l'ancien vent (revue C6).
        *RECU.lock().unwrap_or_else(|e| e.into_inner()) = VentJoueur::default();
        return;
    };
    if local.uuid() != player.uuid() {
        return;
    }
    let recu = match VENT.get_existing(host.attachments(), Holder::Player(player.uuid())) {
        Ok(Some(v)) => v,
        _ => VentJoueur::default(),
    };
    *RECU.lock().unwrap_or_else(|e| e.into_inner()) = recu;
    let cible = vent::force_qui_pousse(recu.force);
    let entite = player.entity();
    let lu = (
        entite.position(host),
        entite.velocity(host),
        player.level(host).and_then(|l| l.game_time(host)),
    );
    let (Some(position), Some(vitesse), Some(tic)) = lu else {
        // Sans horloge ni position, ni poussée ni signe (revue S1).
        return couper();
    };
    if cible <= 0.0 || !peut_etre_pousse(host, player) || !a_decouvert(host, position, recu.cap) {
        couper();
        // Une tempête approche ou monte, sans pousser encore : un filet de poussière l'annonce,
        // aux mêmes conditions que la poussée (à pied, à découvert). De 1 à 6 grains tous les 4 tics,
        // contre 16 à 32 tous les 2 tics quand elle pousse.
        if cible <= 0.0
            && recu.filet > 0.0
            && tic % 4 == 0
            && peut_etre_pousse(host, player)
            && a_decouvert(host, position, recu.cap)
        {
            let n = grains_du_filet(recu.filet);
            let teinte = teinte_ici(host, position, tic);
            let vue = regard(&entite, host);
            poussiere(host, position, vue, recu.cap, n, 0.0, teinte);
        }
        return;
    }
    let (sentie, annoncer_montee, annoncer_rafale) = {
        let mut s = SENTI.lock().unwrap_or_else(|e| e.into_inner());
        let montee = vent::montee_a_annoncer(s.force, cible) && tic.saturating_sub(s.montee) >= ENTRE_MONTEES;
        if montee {
            s.montee = tic;
        }
        let rafale = !montee && vent::rafale_a_annoncer(recu.graine, tic) && s.rafale != tic;
        if rafale {
            s.rafale = tic;
        }
        // Le joueur qui sort d'un abri reprend le vent depuis le seuil : il est poussé dès que la
        // poussière le montre, puis la force monte en 4 s.
        s.force = vent::lisser(s.force.max(vent::SENSIBLE), cible);
        (s.force, montee, rafale)
    };
    let rafale = vent::rafale(recu.graine, tic);
    let accroupi = entite.is_crouching(host).unwrap_or(false);
    let nouvelle = vent::poussee(vitesse, recu.cap, sentie * rafale, accroupi);
    if nouvelle != vitesse {
        host.set_local_player_velocity(nouvelle);
    }
    // Les signes, toujours quand le vent pousse : un souffle et une bouffée de poussière avant la
    // montée et avant chaque rafale, de la poussière qui file tant qu'il pousse.
    if annoncer_montee || annoncer_rafale {
        souffle(host, position, if annoncer_montee { 0.7 } else { 0.4 });
        let teinte = teinte_ici(host, position, tic);
        let vue = regard(&entite, host);
        poussiere(host, position, vue, recu.cap, 48, sentie, teinte);
    } else if tic % 2 == 0 {
        // Bien visible tant qu'il pousse : de 16 à 32 grains tous les deux tics (quatrième passe) ;
        // la bouffée qui annonce une rafale en a 48, pour se distinguer (revue E3).
        let n = ((16.0 + 6.0 * sentie * rafale) as u32).min(32);
        let teinte = teinte_ici(host, position, tic);
        let vue = regard(&entite, host);
        poussiere(host, position, vue, recu.cap, n, sentie * rafale, teinte);
    }
}

/// Ce que le client lit de son joueur ; la règle est `vent::peut_etre_pousse`.
fn peut_etre_pousse(host: &dyn ClientHost, player: PlayerRef) -> bool {
    let entite = player.entity();
    let Some(vivant) = host.living(entite) else { return false };
    vent::peut_etre_pousse(&vent::Corps {
        spectateur: player.is_spectator(host),
        creatif: player.is_creative(host),
        vol: player.abilities(host).is_some_and(|a| a.flying),
        monde_principal: player.dimension(host).is_some_and(|d| d.to_string() == lecture::OVERWORLD),
        // `is_passenger` est réservé au serveur ; `vehicle` lit la monture du joueur local dès le
        // tic où il monte (revue C1 de la troisième passe).
        passager: if entite.vehicle(host).is_some() { Some(true) } else { entite.is_passenger(host) },
        eau: entite.is_in_water(host),
        lave: entite.is_in_lava(host),
        echelle: vivant.is_climbing(host),
        elytres: vivant.is_gliding(host),
        lit: vivant.is_sleeping(host),
        sante: vivant.health(host),
    })
}

/// Le joueur a le ciel au-dessus de lui (rien qui arrête le mouvement plus haut : feuilles et vitres
/// comprises) et pas de mur de deux blocs à un ou deux blocs au vent. Un abri, même sommaire, coupe
/// le vent.
fn a_decouvert(host: &dyn ClientHost, position: [f64; 3], cap: f32) -> bool {
    let colonnes = vent::colonnes_au_vent(position, cap);
    match host.client_surface_heights(&colonnes, Heightmap::MotionBlocking) {
        // Colonne pas encore reçue : prudence, pas de poussée (`vent::a_decouvert`).
        Ok(h) => vent::a_decouvert(bloc_des_pieds(position[1]), &h),
        Err(_) => false,
    }
}

fn souffle(host: &dyn ClientHost, position: [f64; 3], volume: f32) {
    let mut s = SoundPlay::at(SOUFFLE, SoundSource::Weather, position);
    s.volume = volume;
    let _ = host.play_local_sound(&s, 0);
}

/// Les grains du filet qui annonce la tempête : de 1 à 6 à mesure que son vent monte (`filet`).
fn grains_du_filet(filet: f32) -> u32 {
    if filet.is_finite() { 1 + (filet.clamp(0.0, 1.0) * 5.0).round() as u32 } else { 0 }
}

/// Où regarde le joueur, à plat : (x, z) unitaire, d'après son lacet (0 : vers le sud, +z).
fn regard(entite: &mod_api::EntityRef, host: &dyn ClientHost) -> (f64, f64) {
    let lacet = entite.rotation(host).map(|r| r[0]).filter(|l| l.is_finite()).unwrap_or(0.0);
    let r = (lacet as f64).to_radians();
    (-r.sin(), r.cos())
}

/// `n` grains de poussière de la teinte du sol, qui filent dans le sens du vent près du sol pour la
/// plupart, et traversent le champ de vision : ils naissent autour d'un point à 5 blocs devant le
/// joueur, en amont du vent (essai en jeu : semés tout autour de lui, on en voyait peu).
fn poussiere(host: &mut dyn ClientHost, p: [f64; 3], regard: (f64, f64), cap: f32, n: u32, force: f32, teinte: u32) {
    static TIRAGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x57_49_4E_44);
    let Some(&cle) = POUSSIERE.get() else { return };
    let graine = TIRAGES.fetch_add(0x9E37_79B9, std::sync::atomic::Ordering::Relaxed);
    let mut h = crate::domaine::meteo::Hasard::new(graine);
    let (dx, dz) = vent::vers(cap);
    // De 0,5 à 1 bloc par tic : l'œil suit le grain.
    let vitesse = 0.35 + 0.15 * force.clamp(0.0, vent::FORCE_MAX) as f64;
    let devant = (p[0] + regard.0 * 5.0, p[2] + regard.1 * 5.0);
    for _ in 0..n.min(48) {
        let longueur = 8.0 + h.fraction() as f64 * 6.0;
        // Le milieu de sa course passe près du point devant le joueur.
        let x = devant.0 - dx * longueur / 2.0 + (h.fraction() as f64 - 0.5) * 10.0;
        let z = devant.1 - dz * longueur / 2.0 + (h.fraction() as f64 - 0.5) * 10.0;
        let haut = h.fraction() as f64;
        let y = p[1] + 0.1 + haut * haut * 2.6;
        let cible = [x + dx * longueur, y + (h.fraction() as f64 - 0.3) * 0.8, z + dz * longueur];
        let ticks = (longueur / vitesse).round().clamp(4.0, 60.0) as i32;
        let options = mod_api::ParticleOptions::trail(cle, cible, vent::rgb(teinte, h.fraction() * 2.0 - 1.0), ticks);
        let _ = host.add_particle(&options, [x, y, z], [0.0, 0.0, 0.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_tempete_ne_souffle_ni_sous_terre_ni_vent_coupe() {
        let m = etat::ContexteMonde::default();
        let r = crate::domaine::reglages::Reglages::default();
        let (d, mj) = serveur::date_et_meteo(&m, &r);
        // Ces deux cas sortent avant la tempête d'un opérateur : rien ne dépend d'un autre essai.
        assert_eq!(tempete_au_lieu(&m, &d, &mj, "minecraft:plains", true, 70.0, &r), 0.0, "sous terre");
        let coupe = crate::domaine::reglages::Reglages { vent_actif: false, ..r.clone() };
        assert_eq!(tempete_au_lieu(&m, &d, &mj, "minecraft:plains", false, 70.0, &coupe), 0.0, "vent coupé");
    }

    #[test]
    fn le_filet_grossit_avec_le_vent_de_la_tempete() {
        assert_eq!(grains_du_filet(0.05), 1);
        assert_eq!(grains_du_filet(0.5), 4);
        assert_eq!(grains_du_filet(1.0), 6);
        assert_eq!(grains_du_filet(7.0), 6);
        assert_eq!(grains_du_filet(f32::NAN), 0);
    }

    #[test]
    fn la_teinte_du_sol_se_relit_chaque_seconde() {
        assert!(!teinte_a_jour(1_000, None), "jamais lue");
        assert!(teinte_a_jour(1_000, Some(990)));
        assert!(!teinte_a_jour(1_020, Some(1_000)));
        assert!(!teinte_a_jour(990, Some(1_000)), "horloge revenue en arrière (autre monde)");
        assert!(!teinte_a_jour(5, Some(i64::MIN)));
    }

    #[test]
    fn les_pieds_comptent_le_bloc_ou_l_on_se_tient() {
        assert_eq!(bloc_des_pieds(64.0), 64, "sur un bloc plein");
        assert_eq!(bloc_des_pieds(64.9375), 65, "sur un chemin ou une terre labourée");
        assert_eq!(bloc_des_pieds(64.5), 65, "sur une dalle");
        assert_eq!(bloc_des_pieds(64.2), 64, "en l'air juste au-dessus d'un bloc");
    }

    #[test]
    fn la_tempete_d_un_operateur_est_bornee_et_s_arrete() {
        oublier_le_monde();
        assert_eq!(forcer(500.0), (None, vent::TEMPETE_MAX_KMH));
        assert_eq!(forcee().map(|(k, _)| k), Some(vent::TEMPETE_MAX_KMH));
        assert!(forcee().is_some_and(|(_, reste)| reste > 0 && reste <= DUREE_FORCEE));
        assert_eq!(forcer(f32::NAN), (Some(vent::TEMPETE_MAX_KMH), 0.0), "rend la tempête d'avant");
        assert_eq!(forcee(), None);
        forcer(120.0);
        assert_eq!(forcer(0.0), (Some(120.0), 0.0));
        assert_eq!(forcee(), None, "0 l'arrête");
        assert_eq!(forcer(0.0), (None, 0.0), "rien à arrêter");
        forcer(90.0);
        oublier_le_monde();
        assert_eq!(forcee(), None, "un autre monde l'efface");
    }

    #[test]
    fn le_vent_traverse_la_piece_jointe_sans_rien_inventer() {
        let codec = VENT.codec.as_ref().expect("codec");
        let v = VentJoueur { force: 1.25, kmh: 120.0, cap: 271.0, abri: true, graine: 0xDEAD_BEEF, en_selle: true, filet: 0.45 };
        let c = (codec.encode)(&v).expect("encodage");
        assert_eq!((codec.decode)(&c).expect("décodage"), v);
        // Sauvé avant la troisième passe, sans `en_selle` : à pied (revue F8).
        let mut ancien = c.clone();
        ancien.remove(&"en_selle".into());
        assert!(!(codec.decode)(&ancien).expect("décodage").en_selle);
        // Sauvé avant le filet (quatrième passe) : aucun filet.
        ancien.remove(&"filet".into());
        assert_eq!((codec.decode)(&ancien).expect("décodage").filet, 0.0);
        let mut c3 = c.clone();
        c3.insert("filet".into(), mod_api::Tag::Float(f32::NAN.to_bits()));
        assert_eq!((codec.decode)(&c3).expect("décodage").filet, 0.0);
        c3.insert("filet".into(), mod_api::Tag::Float(9.0_f32.to_bits()));
        assert_eq!((codec.decode)(&c3).expect("décodage").filet, 1.0);
        // Une valeur retouchée ou d'une version plus récente : bornée, ou pas de vent.
        let mut c2 = c.clone();
        c2.insert("force".into(), mod_api::Tag::Float(f32::INFINITY.to_bits()));
        assert_eq!((codec.decode)(&c2).expect("décodage").force, 0.0);
        c2.insert("force".into(), mod_api::Tag::Float(99.0_f32.to_bits()));
        assert_eq!((codec.decode)(&c2).expect("décodage").force, vent::FORCE_MAX);
        c2.insert("v".into(), mod_api::Tag::Long(2));
        assert_eq!((codec.decode)(&c2).expect("décodage"), VentJoueur::default());
    }
}
