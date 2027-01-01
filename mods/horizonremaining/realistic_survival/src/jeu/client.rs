//! Côté client : lecture de l'état reçu, HUD, ciel, brouillard, couleurs, shaders, musique.
//! Le client ne modifie jamais l'état gardé (règle 5 de l'architecture).

use mod_api::{ClientHost, DrawContext, GuiLayer, GuiLayerPlacement, Holder, MusicLayer};

use crate::domaine::ambiance::{self, Ecoute, Etalonnage};
use std::sync::Arc;

use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

use crate::domaine::reglages::Reglages;
use crate::domaine::saisons::{Date, Famille, date_effective, famille_du_biome};
use crate::jeu::etat::{self, JOUEUR, PARTAGE, VueClient};

pub const COUCHE_HUD: &str = "realistic_survival:jauges";

/// Le serveur a envoyé un état d'une version plus récente du mod : on ne montre rien plutôt qu'un
/// état par défaut inventé. Retenu jusqu'à la déconnexion (le compound n'est lu qu'une fois).
static FORMAT_INCONNU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Chaque tick client : copie l'état reçu du serveur pour les hooks de dessin. Un serveur sans le
/// mod (rien de reçu) ou d'un format plus récent laisse la vue « pas prête » : ni HUD ni carnet.
pub fn tick(host: &mut dyn ClientHost) {
    if DOSSIER_INSTANCE.get().is_none() {
        retenir_dossier_instance(host.instance_dir());
    }
    let Some(joueur) = host.local_player() else {
        return;
    };
    let uuid = joueur.uuid();
    let Some(p) = joueur.entity().position(host) else {
        return;
    };
    let holder = Holder::Player(uuid);
    let store = host.attachments();
    if let Ok(Some(c)) = store.saved(holder, JOUEUR.namespace, JOUEUR.name)
        && etat::format_joueur_inconnu(&c)
    {
        FORMAT_INCONNU.store(true, Ordering::Relaxed);
    }
    // `get_existing` et non `get` : `get` poserait l'état par défaut là où le serveur n'a rien envoyé.
    let recu = match JOUEUR.get_existing(store, holder) {
        Ok(Some(e)) if !FORMAT_INCONNU.load(Ordering::Relaxed) => Some(e),
        _ => None,
    };
    noter_le_cout_du_bouleau();
    let Some(e) = recu else {
        etat::verrou(&PARTAGE.client).pret = false;
        couper_la_pluie();
        rendre_les_couleurs_du_jeu(host);
        return;
    };
    // Le client ne lit pas les biomes : la famille de climat et « sous terre » viennent du serveur (G-F1).
    let (famille, sous_terre) = (etat::famille_depuis(e.famille), e.sous_terre);
    {
        let mut v = etat::verrou(&PARTAGE.client);
        *v = VueClient {
            etat: e,
            famille,
            sous_terre,
            y: p[1],
            pret: true,
        };
    }
    // Hors du verrou : le jeu peut redemander les couleurs (`couleurs_biome`) pendant l'appel.
    let vue = etat::vue_client();
    super::hud::tick(&vue);
    rafraichir_couleurs(host, &vue);
    if vue.etat.neige_dessinee && !vue.sous_terre {
        flocons(host, p);
    }
    calculer_la_pluie(host, &vue);
}

// ---------------------------------------------------------------- neige dessinée (lot « sol », C1)

/// Le flocon du jeu (`minecraft:snowflake`, celui de la neige poudreuse), demandé au chargement.
static FLOCON: std::sync::OnceLock<mod_api::ParticleKey> = std::sync::OnceLock::new();

pub fn retenir_flocon(cle: mod_api::ParticleKey) {
    let _ = FLOCON.set(cle);
}

/// Flocons ajoutés autour du joueur à chaque tic, dans un carré de ± `ETENDUE_FLOCONS` blocs, de 3 à
/// 13 blocs au-dessus de sa tête.
const FLOCONS_PAR_TIC: usize = 24;
const ETENDUE_FLOCONS: f64 = 12.0;
/// Part de la pluie du jeu gardée quand il neige ici d'après l'air du mod : le jeu ne sait dessiner
/// que la pluie d'un biome tempéré ; les flocons la remplacent presque.
const PLUIE_SOUS_LA_NEIGE: f32 = 0.2;

/// Il neige chez le joueur d'après l'air du mod, et le jeu y dessinerait de la pluie (le serveur le
/// dit, `EtatJoueur::neige_dessinee`) : des flocons tombent autour de lui. Le jeu ne laisse pas un
/// mod changer la pluie d'un biome en neige ; les flocons sont des particules locales.
fn flocons(host: &mut dyn ClientHost, p: [f64; 3]) {
    static TIRAGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x5EED);
    let Some(&cle) = FLOCON.get() else { return };
    let options = mod_api::ParticleOptions::simple(cle);
    let graine = TIRAGES.fetch_add(0x9E37_79B9, std::sync::atomic::Ordering::Relaxed);
    let mut h = crate::domaine::meteo::Hasard::new(graine);
    for _ in 0..FLOCONS_PAR_TIC {
        let x = p[0] + (h.fraction() as f64 * 2.0 - 1.0) * ETENDUE_FLOCONS;
        let z = p[2] + (h.fraction() as f64 * 2.0 - 1.0) * ETENDUE_FLOCONS;
        let y = p[1] + 3.0 + h.fraction() as f64 * 10.0;
        let derive = (h.fraction() as f64 - 0.5) * 0.04;
        let _ = host.add_particle(&options, [x, y, z], [derive, -0.08, derive]);
    }
}

// ---------------------------------------------------------------- pluie des tropiques (lot « amplitudes »)

/// Ce que `sky_environment` applique, calculé une fois par tic client (`calculer_la_pluie`, revue
/// S3) et rangé en bits de f32 : la force de la pluie et de l'orage des tropiques, le poids de leur
/// règle (0 hors des tropiques, 1 dedans, lissé sur une seconde à la lisière, revue E13), et la
/// pluie et l'orage du monde.
static PLUIE_TROPIQUES: AtomicU32 = AtomicU32::new(0);
static ORAGE_TROPIQUES: AtomicU32 = AtomicU32::new(0);
static POIDS_TROPIQUES: AtomicU32 = AtomicU32::new(0);
static PLUIE_MONDE: AtomicU32 = AtomicU32::new(0);
static ORAGE_MONDE: AtomicU32 = AtomicU32::new(0);
/// Dernier `day_time` reçu par `sky_environment` (revue S4) ; `i64::MIN` : pas encore reçu.
static JOUR_DU_CIEL: AtomicI64 = AtomicI64::new(i64::MIN);
/// Pas d'un tic : une seconde (20 tics) de 0 à 1.
const PAS_LISSAGE: f32 = 1.0 / 20.0;
/// Écart entre la pluie que reçoit `sky_environment` et celle du monde au-delà duquel un autre mod
/// l'a changée : on la lui laisse (revue S7). Un tic de pluie du jeu bouge de 0,01.
const ECART_AUTRE_MOD: f32 = 0.02;

fn lire(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

fn poser(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

/// Rapproche `a` de `cible` d'au plus `PAS_LISSAGE`.
fn lisser(a: &AtomicU32, cible: f32) {
    let v = lire(a);
    poser(a, v + (cible - v).clamp(-PAS_LISSAGE, PAS_LISSAGE));
}

/// Plus de vue (serveur sans le mod, format inconnu) : la pluie du jeu revient d'un coup.
fn couper_la_pluie() {
    poser(&POIDS_TROPIQUES, 0.0);
}

/// Chaque tic client : la pluie des tropiques à dessiner. Le serveur dit si leur règle vaut chez le
/// joueur et si la mousson existe (`EtatJoueur::tropiques`, revue S1, F5) ; le client n'en tire que
/// l'heure, d'après le `day_time` du ciel et le jour des saisons du serveur. Sous terre, rien ne
/// tombe (revue C).
fn calculer_la_pluie(host: &dyn ClientHost, v: &VueClient) {
    use crate::domaine::jour::{self, CielDuJour};
    let code = v.etat.tropiques;
    let actifs = v.pret && code & etat::TROPIQUES_ACTIFS != 0;
    // Une rivière ou une plage d'un désert : la règle du mod vaut aussi, avec une pluie nulle, et la
    // même lisière d'une seconde (retour en jeu du 16/12/2026).
    let regle = actifs || (v.pret && code & etat::PLUIE_MASQUEE != 0);
    let day_time = match JOUR_DU_CIEL.load(Ordering::Relaxed) {
        i64::MIN => jour_client(host),
        d => d,
    };
    let (pluie, orage) = if actifs && !v.sous_terre {
        let jour = jour::jour_de(day_time).saturating_add(v.etat.decalage);
        let fraction = day_time.rem_euclid(24_000) as f32 / 24_000.0;
        let mousson = code & etat::TROPIQUES_MOUSSON != 0;
        let d = date_effective(jour, fraction, v.etat.jours_par_saison.clamp(1, 10_000), mousson);
        let horloge = CielDuJour::du_jour(jour, &v.etat.reglage_jour()).heure_horloge(day_time);
        crate::domaine::meteo::intensites_tropicales(&d, horloge)
    } else {
        (0.0, 0.0)
    };
    lisser(&PLUIE_TROPIQUES, pluie);
    lisser(&ORAGE_TROPIQUES, orage);
    lisser(&POIDS_TROPIQUES, if regle { 1.0 } else { 0.0 });
    let monde = host.local_player().and_then(|p| p.level(host)).and_then(|l| l.weather(host));
    let (pluie_monde, orage_monde) = monde.unwrap_or((0.0, 0.0));
    poser(&PLUIE_MONDE, pluie_monde);
    poser(&ORAGE_MONDE, orage_monde);
}

/// La pluie et l'orage dessinés (`sky_environment`). Sous les tropiques, ceux de l'heure
/// (`calculer_la_pluie`) : l'averse de 18 h et la mousson se voient même quand la météo du monde
/// est au beau, et la pluie du monde ne se voit pas hors d'elles. Sur une rivière ou une plage d'un
/// désert (`etat::PLUIE_MASQUEE`), aucune pluie. L'orage ne descend pas sous celui
/// du monde : la foudre qui tombe ici garde un ciel d'orage (revue E13). Si un autre mod a déjà
/// changé la pluie, on la lui laisse (revue S7). Ailleurs, la pluie du jeu, atténuée quand il neige
/// ici d'après l'air du mod (C1).
pub fn pluie(day_time: i64, rain: &mut f32, thunder: &mut f32) {
    JOUR_DU_CIEL.store(day_time, Ordering::Relaxed);
    let poids = lire(&POIDS_TROPIQUES).clamp(0.0, 1.0);
    if poids > 0.0 {
        let (pluie_monde, orage_monde) = (lire(&PLUIE_MONDE), lire(&ORAGE_MONDE));
        let a_nous = (*rain - pluie_monde).abs() <= ECART_AUTRE_MOD && (*thunder - orage_monde).abs() <= ECART_AUTRE_MOD;
        if a_nous {
            *rain += (lire(&PLUIE_TROPIQUES) - *rain) * poids;
            *thunder += (lire(&ORAGE_TROPIQUES) - *thunder) * poids;
            *thunder = thunder.max(orage_monde);
        }
        return;
    }
    let v = etat::vue_client();
    if v.pret && v.etat.neige_dessinee {
        *rain *= PLUIE_SOUS_LA_NEIGE;
    }
}

/// La date du client pour un `day_time` : seule fonction qui la calcule (ambiance, HUD, carnet).
/// La longueur des saisons et leur marche sont celles du serveur (D5 du lot « jour » ; contre-revue
/// passe 5, JOUR-m1 : le bit `SAISONS_DU_SERVEUR`, plus le réglage du client).
pub fn date_client(v: &VueClient, day_time: i64) -> Date {
    date_effective(
        v.etat.jour,
        day_time.rem_euclid(24_000) as f32 / 24_000.0,
        v.etat.jours_par_saison.clamp(1, 10_000),
        v.etat.tropiques & etat::SAISONS_DU_SERVEUR != 0,
    )
}

fn ambiance_active() -> Option<(VueClient, Arc<Reglages>)> {
    let r = etat::reglages();
    if !r.modules.ambiance {
        return None;
    }
    let v = etat::vue_client();
    if !v.pret {
        return None;
    }
    Some((v, r))
}

fn etalonnage(v: &VueClient, r: &Reglages, day_time: i64) -> Etalonnage {
    let d = date_client(v, day_time);
    // L'horloge avance au rythme du vrai jour (`jeu::jour`) : l'heure solaire se lit telle quelle.
    let h = ambiance::ticks_vers_heure(day_time);
    // La neige au sol éclaire l'image (lot « sol ») : la part couverte vient du serveur.
    let e = ambiance::etalonnage(&d, h, &v.etat.meteo(), v.famille);
    ambiance::reverberation(e, v.etat.neige_sol, v.famille).intensite(r.intensite_ambiance)
}

pub fn brouillard(host: &dyn ClientHost, type_brouillard: mod_api::client::fog::FogType, rgb: &mut [f32; 3]) {
    let Some((v, r)) = ambiance_active() else {
        return;
    };
    let day_time = jour_client(host);
    let teinte = ambiance::teinter(*rgb, &etalonnage(&v, &r, day_time));
    // La brume d'hiver ne touche que l'air libre : ni l'eau, ni la lave, ni la neige poudreuse.
    *rgb = if type_brouillard == mod_api::client::fog::FogType::Atmospheric {
        ambiance::palir(teinte, brume_lissee(part_brume(&v, &r, day_time)))
    } else {
        teinte
    };
}

/// Part de la brume d'hiver, de 0 à 1 : nulle sous terre, dans le Nether et l'End, au désert ;
/// moitié sous les tropiques (Kolann, 15/12/2026 : « l'hiver doit être plus pâle et un peu brumeux
/// sans diminuer la profondeur de champ »).
fn part_brume(v: &VueClient, r: &Reglages, day_time: i64) -> f32 {
    use crate::domaine::saisons::Famille;
    if !r.modules.saisons || v.sous_terre {
        return 0.0;
    }
    let attenuation = match v.famille {
        Famille::Nether | Famille::End | Famille::Aride => return 0.0,
        Famille::Tropicale | Famille::Savane => 0.5,
        Famille::Temperee | Famille::Froide | Famille::Ocean => 1.0,
    };
    ambiance::hiver(&date_client(v, day_time)) * r.intensite_ambiance.clamp(0.0, 1.0) * attenuation
}

/// Brume affichée, lissée d'une image à l'autre (bits d'un `f32`, NaN au départ).
static BRUME_AFFICHEE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x7FC0_0000);

/// La brume de cette image : rapprochée de la voulue, une fois par image (au calcul de la couleur).
fn brume_lissee(voulue: f32) -> f32 {
    let affichee = f32::from_bits(BRUME_AFFICHEE.load(Ordering::Relaxed));
    let nouvelle = ambiance::approcher(affichee, voulue);
    BRUME_AFFICHEE.store(nouvelle.to_bits(), Ordering::Relaxed);
    nouvelle
}

/// La brume de cette image sans la faire avancer (pour les distances).
pub(crate) fn brume_courante() -> f32 {
    let b = f32::from_bits(BRUME_AFFICHEE.load(std::sync::atomic::Ordering::Relaxed));
    if b.is_finite() { b } else { 0.0 }
}

/// La brume d'hiver rapproche le début du brouillard de distance et épaissit un peu le voile de
/// l'air ; la fin du brouillard de distance, la distance de vue, ne bouge pas. Ni l'eau, ni la lave, ni la neige poudreuse ne changent.
pub fn brume(host: &dyn ClientHost, type_brouillard: mod_api::client::fog::FogType, fog: &mut mod_api::client::fog::FogData) {
    if type_brouillard != mod_api::client::fog::FogType::Atmospheric {
        return;
    }
    if ambiance_active().is_none() {
        return;
    }
    let _ = host;
    let part = brume_courante();
    fog.render_distance_start = ambiance::debut_brume(fog.render_distance_start, fog.render_distance_end, part);
    fog.environmental_end = ambiance::fin_voile(fog.environmental_start, fog.environmental_end, part);
}

pub(crate) fn jour_client(host: &dyn ClientHost) -> i64 {
    host.local_player()
        .and_then(|p| p.level(host))
        .and_then(|l| l.day_time(host))
        .unwrap_or(6000)
}

/// Teinte de végétation appliquée en dernier : jour, intensité, couleurs actives, durée des saisons,
/// feuillus, famille du lieu. Quand elle change (un nouveau jour, un réglage, un autre climat autour
/// du joueur), le terrain est reconstruit avec les nouvelles couleurs (G-F2).
#[allow(clippy::type_complexity)]
static DERNIERE_TEINTE: std::sync::Mutex<Option<(i64, u32, bool, u32, bool, u8)>> = std::sync::Mutex::new(None);
/// Ticks client depuis la dernière reconstruction demandée.
static DEPUIS_REPEINT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
/// Une reconstruction prend quelques secondes aux ouvriers du jeu : au plus une toutes les 5 s.
/// Un changement plus rapproché (réglages rechargés en série) attend son tour.
const REPEINT_MIN_TICKS: u32 = 100;

/// Les couleurs des saisons agissent-elles sur la végétation ? La seule condition (revue F2) : l'état
/// du serveur reçu, ses saisons allumées (revue S6 : le bit `SAISONS_DU_SERVEUR`, pas les réglages
/// du client), le module Ambiance du client allumé et une intensité positive (0 coupe tout, NaN
/// aussi).
pub fn couleurs_actives(v: &VueClient, r: &Reglages) -> bool {
    v.pret && r.modules.ambiance && v.etat.tropiques & etat::SAISONS_DU_SERVEUR != 0 && r.intensite_ambiance > 0.0
}

/// La date des couleurs : le jour reçu du serveur, en milieu de matinée, saisons allumées (les
/// couleurs n'agissent pas sans elles).
fn date_des_couleurs(jour: i64, jours_par_saison: u32) -> Date {
    date_effective(jour, 0.25, jours_par_saison.clamp(1, 10_000), true)
}

fn rafraichir_couleurs(host: &mut dyn ClientHost, v: &VueClient) {
    let depuis = DEPUIS_REPEINT.load(Ordering::Relaxed).saturating_add(1);
    DEPUIS_REPEINT.store(depuis, Ordering::Relaxed);
    if depuis < REPEINT_MIN_TICKS {
        return;
    }
    let r = etat::reglages();
    let actives = couleurs_actives(v, &r);
    // La durée des saisons change la saison du jour : un réglage à chaud repeint tout de suite (P2-m4).
    let cle = (
        v.etat.jour,
        r.intensite_ambiance.to_bits(),
        actives,
        v.etat.jours_par_saison,
        r.feuillus,
        v.famille as u8,
    );
    let change = {
        let mut d = etat::verrou(&DERNIERE_TEINTE);
        let change = *d != Some(cle);
        *d = Some(cle);
        change
    };
    if change {
        DEPUIS_REPEINT.store(0, Ordering::Relaxed);
        poser_les_feuillus((actives && r.feuillus).then_some((v.etat.jour, v.etat.jours_par_saison, v.famille)));
        // S4 : le jeu ne reconstruit le terrain que si une couleur de biome change. Le bouleau change
        // avec les feuillus du biome le même jour, donc en même temps ; mais autour d'un joueur qui
        // n'a que des biomes laissés tels quels (océan, désert, Nether), ou un jour où l'arrondi à
        // 1/255 ne bouge aucun biome, sa nouvelle teinte attend que les sections soient remaillées
        // d'elles-mêmes. L'API n'a pas de reconstruction forcée : défaut accepté tant qu'il reste rare.
        host.refresh_biome_colors();
    }
}

/// Le client quitte le monde : la teinte sera recalculée et posée au suivant, le format relu, et le
/// bouleau reprend sa couleur du jeu (revues F1, E10, S1).
pub fn oublier_les_couleurs() {
    *etat::verrou(&DERNIERE_TEINTE) = None;
    DEPUIS_REPEINT.store(u32::MAX, std::sync::atomic::Ordering::Relaxed);
    FORMAT_INCONNU.store(false, std::sync::atomic::Ordering::Relaxed);
    poser_les_feuillus(None);
    oublier_la_pluie_et_la_brume();
}

/// La pluie des tropiques et la brume d'hiver du monde quitté ne fuient pas dans le suivant
/// (contre-revue passe 5, AMP-M1 et P4-M2).
fn oublier_la_pluie_et_la_brume() {
    for a in [&PLUIE_TROPIQUES, &ORAGE_TROPIQUES, &POIDS_TROPIQUES, &PLUIE_MONDE, &ORAGE_MONDE] {
        a.store(0, Ordering::Relaxed);
    }
    JOUR_DU_CIEL.store(i64::MIN, Ordering::Relaxed);
    BRUME_AFFICHEE.store(f32::NAN.to_bits(), Ordering::Relaxed);
}

/// Rien n'est reçu du serveur (serveur sans le mod, format inconnu) : le bouleau reprend sa couleur
/// du jeu, et le terrain se repeint une fois s'il ne l'avait pas (revues F1, E10, S1).
fn rendre_les_couleurs_du_jeu(host: &mut dyn ClientHost) {
    let avant = FEUILLUS_ACTIFS.load(Ordering::Relaxed) || TEINTE_BOULEAU.load(Ordering::Relaxed) != BOULEAU_DU_JEU;
    poser_les_feuillus(None);
    if avant {
        *etat::verrou(&DERNIERE_TEINTE) = None;
        host.refresh_biome_colors();
    }
}

/// La famille d'un biome pour ses couleurs (revues F6, F7). Le crochet des couleurs ne donne pas la
/// température du biome : les biomes froids du jeu de base se lisent à leur nom (`froid_du_jeu`), les
/// autres comptent pour tempérés. Une rivière ou une plage prend la famille des terres autour du
/// joueur (`famille_ici`, envoyée par le serveur d'après `climat::famille_du_lieu`), comme son climat ;
/// la mer, et une eau vue depuis la mer, le Nether ou l'End, gardent la leur. Les variantes gelées
/// (`frozen_river`, `snowy_beach`, `stony_shore`) sont des terres froides, comme pour le climat.
/// Limite : une rivière loin du joueur prend aussi les terres du joueur.
pub fn famille_des_couleurs(biome: &str, famille_ici: Famille) -> Famille {
    let nom = biome.rsplit(':').next().unwrap_or(biome);
    let f = famille_du_biome(biome, if froid_du_jeu(nom) { 0.0 } else { 0.8 });
    if crate::domaine::climat::eau_des_terres(biome, f) {
        return match famille_ici {
            Famille::Ocean | Famille::Nether | Famille::End => f,
            terres => terres,
        };
    }
    f
}

/// Les biomes du jeu de base dont la température est de 0,3 ou moins (familles froides du climat).
fn froid_du_jeu(nom: &str) -> bool {
    ambiance::biome_enneige(nom)
        || nom.contains("taiga")
        || matches!(
            nom,
            "windswept_hills" | "windswept_forest" | "windswept_gravelly_hills" | "stony_shore" | "snowy_slopes"
        )
}

/// La règle des feuillus caducs s'applique-t-elle aux feuilles de ce biome ? Familles tempérée et
/// froide, et biomes du jeu de base seulement : un biome d'un autre mod garde l'ancienne règle, ses
/// sapins ou sa forêt tropicale ne brunissent pas (revue F7).
pub fn feuillus_ici(biome: &str, famille: Famille) -> bool {
    biome.starts_with("minecraft:") && matches!(famille, Famille::Temperee | Famille::Froide)
}

/// Couleurs de l'herbe et du feuillage d'un biome selon la saison. Le Nether, l'End, les déserts et
/// l'océan gardent les leurs ; les tropiques changent deux fois moins (§7.4 d, G-F2).
pub fn couleurs_biome(biome: &str, colors: &mut mod_api::BiomeColors) {
    let v = etat::vue_client();
    let r = etat::reglages();
    if !couleurs_actives(&v, &r) {
        return;
    }
    let d = date_des_couleurs(v.etat.jour, v.etat.jours_par_saison);
    colorer(biome, colors, &d, v.famille, &r);
}

/// `couleurs_biome`, pour une date et la famille du lieu du joueur (couleurs déjà actives).
pub fn colorer(biome: &str, colors: &mut mod_api::BiomeColors, d: &Date, famille_ici: Famille, r: &Reglages) {
    // Une seule lecture de la famille (revue F2).
    let famille = famille_des_couleurs(biome, famille_ici);
    let attenuation = match famille {
        Famille::Nether | Famille::End | Famille::Aride | Famille::Ocean => return,
        Famille::Tropicale | Famille::Savane => 0.5,
        Famille::Temperee | Famille::Froide => 1.0,
    };
    let force = r.intensite_ambiance.clamp(0.0, 1.0) * attenuation;
    // Printemps : la végétation s'avive (saturation et éclat), sauf dans la neige ; hiver : elle se
    // ternit avant de tirer vers le gris-vert froid, ou la paille en famille tempérée (E4).
    let enneige = ambiance::biome_enneige(biome);
    let eclat_printemps = if enneige { 0.0 } else { ambiance::printemps(d) * force };
    let (sat, eclat) = ambiance::reglage_vegetation(eclat_printemps, ambiance::hiver(d) * force);
    let (cible, part) = ambiance::vegetation(d, famille);
    let selon_l_herbe = |c: u32| {
        let terne = ambiance::saturer(c, sat, eclat);
        if part * force > 0.0 { ambiance::melanger_couleur(terne, cible, part * force) } else { terne }
    };
    colors.grass = (colors.grass & 0xFF00_0000) | selon_l_herbe(colors.grass);
    // Le feuillage des feuillus caducs (chêne, chêne noir, lianes) roussit puis brunit, sans être
    // dilué par l'intensité (E1) ; ailleurs, il suit l'herbe (à moitié sous les tropiques, F5).
    colors.foliage = (colors.foliage & 0xFF00_0000)
        | if r.feuillus && feuillus_ici(biome, famille) {
            ambiance::teinte_feuillus(colors.foliage, ambiance::Essence::Chene, d, 1.0, enneige)
        } else {
            selon_l_herbe(colors.foliage)
        };
}

/// La couleur fixe que le jeu donne aux feuilles de bouleau (`FoliageColor.FOLIAGE_BIRCH`), hors de
/// la couleur du biome. L'épicéa garde la sienne : un conifère ne change pas.
pub const BOULEAU_DU_JEU: u32 = 0x0080_A755;

// L'état des feuillus lu par les ouvriers du maillage (`BouleauDuBiome`, `TeinteBouleau`) : posé par
// le tic client (`poser_les_feuillus`), lu sans verrou.
//
// S5 : le contrat de `BlockTintSource` et de `BiomeColorResolver` dit « keeps no mutable state » et
// les appelle sur les ouvriers du maillage ; l'exemple du SDK ne lit qu'une valeur posée à
// l'enregistrement. Nous lisons des valeurs changées en cours de partie par le tic client : cela
// suppose que les ouvriers voient la même mémoire que le tic (vrai aujourd'hui, vu en jeu le
// 16/12/2026). Une version d'Horizon qui donnerait à chaque ouvrier sa propre instance laisserait les
// bouleaux verts, sans erreur : à recontrôler à chaque montée de version du SDK, par une capture
// d'automne.
static FEUILLUS_ACTIFS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static JOUR_FEUILLUS: AtomicI64 = AtomicI64::new(0);
static JPS_FEUILLUS: AtomicU32 = AtomicU32::new(28);
static FAMILLE_ICI: AtomicU32 = AtomicU32::new(0);
/// La teinte du bouleau hors du monde (un bloc dans un wagonnet), dans la famille du joueur :
/// 0xRRGGBB.
static TEINTE_BOULEAU: AtomicU32 = AtomicU32::new(BOULEAU_DU_JEU);

/// Pose l'état des feuillus pour les ouvriers : `None` rend la couleur du jeu au bouleau.
fn poser_les_feuillus(etat_: Option<(i64, u32, Famille)>) {
    match etat_ {
        Some((jour, jps, famille)) => {
            JOUR_FEUILLUS.store(jour, Ordering::Relaxed);
            JPS_FEUILLUS.store(jps, Ordering::Relaxed);
            FAMILLE_ICI.store(famille as u32, Ordering::Relaxed);
            let d = date_des_couleurs(jour, jps);
            let main = if feuillus_ici("minecraft:forest", famille_des_couleurs("minecraft:forest", famille)) {
                ambiance::teinte_feuillus(BOULEAU_DU_JEU, ambiance::Essence::Bouleau, &d, 1.0, false)
            } else {
                BOULEAU_DU_JEU
            };
            TEINTE_BOULEAU.store(main, Ordering::Relaxed);
            FEUILLUS_ACTIFS.store(true, Ordering::Relaxed);
        }
        None => {
            FEUILLUS_ACTIFS.store(false, Ordering::Relaxed);
            TEINTE_BOULEAU.store(BOULEAU_DU_JEU, Ordering::Relaxed);
        }
    }
}

/// La teinte du bouleau dans un biome, à une date et pour la famille du lieu du joueur : la règle des
/// feuillus (`ambiance::teinte_feuillus`, la même que pour le chêne) là où elle s'applique
/// (`feuillus_ici`), sinon la couleur du jeu : un bouleau planté au désert ou dans la jungle ne
/// change pas (revues F3, E11).
pub fn teinte_bouleau(biome: &str, d: &Date, famille_ici: Famille) -> u32 {
    let famille = famille_des_couleurs(biome, famille_ici);
    if !feuillus_ici(biome, famille) {
        return BOULEAU_DU_JEU;
    }
    ambiance::teinte_feuillus(BOULEAU_DU_JEU, ambiance::Essence::Bouleau, d, 1.0, ambiance::biome_enneige(biome))
}

/// Le résolveur de couleur du bouleau (`register_color_resolvers`) : le jeu le mêle sur les biomes
/// autour de chaque feuille, comme le feuillage du biome, et le garde en cache le temps d'un maillage.
pub struct BouleauDuBiome;

impl mod_api::BiomeColorResolver for BouleauDuBiome {
    fn color(&self, biome: &str, _info: &mod_api::ResolverBiome, _x: f64, _z: f64) -> u32 {
        if !FEUILLUS_ACTIFS.load(Ordering::Relaxed) {
            return BOULEAU_DU_JEU;
        }
        let debut = std::time::Instant::now();
        let d = date_des_couleurs(JOUR_FEUILLUS.load(Ordering::Relaxed), JPS_FEUILLUS.load(Ordering::Relaxed));
        let ici = etat::famille_depuis(FAMILLE_ICI.load(Ordering::Relaxed) as u8);
        let c = teinte_bouleau(biome, &d, ici);
        COUT_RESOLVEUR.noter(debut);
        c
    }
}

/// Le coût du bouleau sur les ouvriers du maillage (revue S2) : appels et nanosecondes, écrits au
/// journal toutes les dix secondes où il y en a eu (`noter_le_cout_du_bouleau`).
struct Cout {
    appels: AtomicU64,
    ns: AtomicU64,
}

impl Cout {
    const fn new() -> Self {
        Cout { appels: AtomicU64::new(0), ns: AtomicU64::new(0) }
    }

    fn noter(&self, debut: std::time::Instant) {
        self.appels.fetch_add(1, Ordering::Relaxed);
        self.ns.fetch_add(debut.elapsed().as_nanos().min(u64::MAX as u128) as u64, Ordering::Relaxed);
    }

    fn prendre(&self) -> (u64, u64) {
        (self.appels.swap(0, Ordering::Relaxed), self.ns.swap(0, Ordering::Relaxed))
    }
}

static COUT_RESOLVEUR: Cout = Cout::new();
static COUT_FEUILLES: Cout = Cout::new();
static TICS_DU_COUT: AtomicU32 = AtomicU32::new(0);

/// Toutes les 200 tics client (10 s), le coût du bouleau au journal, s'il y en a eu : feuilles
/// teintées (mélange du jeu compris) et couleurs de biome calculées par le mod.
fn noter_le_cout_du_bouleau() {
    if TICS_DU_COUT.fetch_add(1, Ordering::Relaxed) < 200 {
        return;
    }
    TICS_DU_COUT.store(0, Ordering::Relaxed);
    let (feuilles, ns_feuilles) = COUT_FEUILLES.prendre();
    let (resolutions, ns_resolutions) = COUT_RESOLVEUR.prendre();
    if feuilles == 0 && resolutions == 0 {
        return;
    }
    rapport_bouleau(&format!(
        "{feuilles} feuilles teintées en {:.2} ms (mélange du jeu compris), dont {resolutions} couleurs de biome en {:.2} ms, sur les ouvriers du maillage",
        ns_feuilles as f64 / 1e6,
        ns_resolutions as f64 / 1e6,
    ));
}

/// Variable d'environnement qui active l'écriture du fichier de diagnostic du bouleau (essais
/// seulement ; valeurs acceptées : `1`, `true`, `oui` ; désactivée chez le joueur, C4-portage).
const VAR_JOURNAL_BOULEAU: &str = "REALISTIC_SURVIVAL_JOURNAL_BOULEAU";
const FICHIER_JOURNAL_BOULEAU: &str = "logs/realistic_survival-bouleau.txt";
/// Plafond du fichier de diagnostic du bouleau lorsqu'il est activé pour un essai (64 Kio).
const TAILLE_MAX_JOURNAL_BOULEAU: u64 = 64 * 1024;

struct EtatFichierBouleau {
    fichier: Option<std::fs::File>,
    initialise: bool,
    octets_ecrits: u64,
    plafond_atteint: bool,
    erreur_signalee: bool,
    en_attente: Option<String>,
}

impl EtatFichierBouleau {
    const fn new() -> Self {
        EtatFichierBouleau {
            fichier: None,
            initialise: false,
            octets_ecrits: 0,
            plafond_atteint: false,
            erreur_signalee: false,
            en_attente: None,
        }
    }
}

static ETAT_FICHIER_BOULEAU: std::sync::Mutex<EtatFichierBouleau> =
    std::sync::Mutex::new(EtatFichierBouleau::new());
static DOSSIER_INSTANCE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Mémorise le dossier d'instance dès le premier tick client (C3 : jamais de CWD incertain),
/// puis vide la ligne de démarrage en attente si le mode d'essai est actif.
fn retenir_dossier_instance(dossier: std::path::PathBuf) {
    if DOSSIER_INSTANCE.set(dossier).is_err() {
        return;
    }
    if !fichier_bouleau_active() {
        return;
    }
    let Some(base) = DOSSIER_INSTANCE.get() else {
        return;
    };
    let mut garde = etat::verrou(&ETAT_FICHIER_BOULEAU);
    if let Some(ligne) = garde.en_attente.take() {
        let chemin = base.join(FICHIER_JOURNAL_BOULEAU);
        ecrire_fichier_bouleau_dans(&chemin, &ligne, &mut garde, TAILLE_MAX_JOURNAL_BOULEAU);
    }
}

fn est_reparse_ou_lien(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Ouvre le fichier de diagnostic sans suivre les liens symboliques ni jonctions, vérifie le
/// descripteur ouvert puis seulement remet sa taille à zéro (pas de fenêtre TOCTOU avec `truncate`).
fn ouvrir_fichier_bouleau_sur(chemin: &std::path::Path) -> Result<std::fs::File, &'static str> {
    use std::io::{Seek, SeekFrom};
    if let Some(parent) = chemin.parent()
        && !parent.as_os_str().is_empty()
    {
        let meta_parent = std::fs::symlink_metadata(parent).map_err(|_| "dossier parent absent ou illisible")?;
        if !meta_parent.file_type().is_dir() || est_reparse_ou_lien(&meta_parent) {
            return Err("dossier parent refusé (lien ou non-répertoire)");
        }
    }
    match std::fs::symlink_metadata(chemin) {
        Ok(meta) => {
            if !meta.file_type().is_file() || est_reparse_ou_lien(&meta) {
                return Err("cible refusée (lien ou non-fichier)");
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("métadonnées de la cible illisibles"),
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Constante noyau par architecture (sans dépendance externe `libc`) :
        // sur aarch64/arm/powerpc, 0x20000 vaut O_LARGEFILE et O_NOFOLLOW vaut 0x8000 (0100000 octal).
        #[cfg(any(
            target_arch = "aarch64",
            target_arch = "arm",
            target_arch = "powerpc",
            target_arch = "powerpc64"
        ))]
        const O_NOFOLLOW: i32 = 0x8000;
        #[cfg(any(
            target_arch = "x86",
            target_arch = "x86_64",
            target_arch = "riscv32",
            target_arch = "riscv64",
            target_arch = "loongarch64",
            target_arch = "s390x",
            target_arch = "mips",
            target_arch = "mips64",
            target_arch = "sparc",
            target_arch = "sparc64"
        ))]
        const O_NOFOLLOW: i32 = 0x20000;
        #[cfg(any(
            target_arch = "aarch64",
            target_arch = "arm",
            target_arch = "powerpc",
            target_arch = "powerpc64",
            target_arch = "x86",
            target_arch = "x86_64",
            target_arch = "riscv32",
            target_arch = "riscv64",
            target_arch = "loongarch64",
            target_arch = "s390x",
            target_arch = "mips",
            target_arch = "mips64",
            target_arch = "sparc",
            target_arch = "sparc64"
        ))]
        opts.custom_flags(O_NOFOLLOW);
    }
    #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const O_NOFOLLOW: i32 = 0x0100;
        opts.custom_flags(O_NOFOLLOW);
    }
    let mut f = opts.open(chemin).map_err(|_| "ouverture impossible")?;
    let meta_ouvert = f.metadata().map_err(|_| "métadonnées du descripteur illisibles")?;
    if !meta_ouvert.is_file() || est_reparse_ou_lien(&meta_ouvert) {
        return Err("descripteur refusé (lien ou non-fichier)");
    }
    f.set_len(0).map_err(|_| "remise à zéro impossible")?;
    f.seek(SeekFrom::Start(0)).map_err(|_| "positionnement impossible")?;
    Ok(f)
}

/// Retire tout caractère de contrôle (C0/C1, `\n`, `\r`, `\x1b`, `\0`) et les séparateurs de ligne
/// Unicode avant d'écrire au journal du mod ou dans le fichier de diagnostic (revue C4-cyber).
fn nettoyer_ligne_bouleau(ligne: &str) -> String {
    ligne
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c })
        .collect()
}

fn avis_plafond_bouleau(plafond: u64) -> String {
    let taille = if plafond > 0 && plafond.is_multiple_of(1024) {
        format!("{} Kio", plafond / 1024)
    } else {
        format!("{plafond} octets")
    };
    format!("(plafond {taille} atteint — suite sur la sortie d'erreur [realistic_survival])")
}

/// Le fichier de diagnostic du bouleau n'est écrit qu'en mode d'essai explicite.
/// Retourne `(actif, valeur_inconnue)` pour signaler une faute de frappe en essai (revue E4).
fn evaluer_var_bouleau(valeur: Option<&str>) -> (bool, bool) {
    let Some(brute) = valeur else {
        return (false, false);
    };
    let norm = brute.trim().to_ascii_lowercase();
    match norm.as_str() {
        "1" | "true" | "oui" => (true, false),
        "" | "0" | "false" | "non" => (false, false),
        _ => (false, true),
    }
}

fn fichier_bouleau_active() -> bool {
    static ACTIF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ACTIF.get_or_init(|| {
        let v = std::env::var(VAR_JOURNAL_BOULEAU).ok();
        let (actif, inconnue) = evaluer_var_bouleau(v.as_deref());
        if inconnue {
            super::serveur::journal(&format!(
                "bouleau : valeur de {VAR_JOURNAL_BOULEAU} non reconnue (attendu : 1, true ou oui) ; fichier de diagnostic laissé éteint"
            ));
        }
        actif
    })
}

/// Écrit une ligne dans un fichier de diagnostic du bouleau remis à zéro au démarrage et plafonné.
/// Ouvre le descripteur une seule fois sans fenêtre TOCTOU, refuse les liens symboliques et ne
/// crée pas le dossier parent s'il n'existe pas.
fn ecrire_fichier_bouleau_dans(
    chemin: &std::path::Path,
    ligne: &str,
    etat_fichier: &mut EtatFichierBouleau,
    plafond: u64,
) {
    use std::io::Write;
    if etat_fichier.plafond_atteint {
        return;
    }
    if !etat_fichier.initialise {
        match ouvrir_fichier_bouleau_sur(chemin) {
            Ok(f) => {
                etat_fichier.fichier = Some(f);
                etat_fichier.initialise = true;
                etat_fichier.octets_ecrits = 0;
            }
            Err(raison) => {
                if !etat_fichier.erreur_signalee {
                    etat_fichier.erreur_signalee = true;
                    super::serveur::journal(&format!(
                        "bouleau : fichier de diagnostic non ouvert ({raison})"
                    ));
                }
                // Si la cible ou le parent est refusé par sécurité (lien / non-fichier), couper net.
                if raison.contains("refusé") {
                    etat_fichier.plafond_atteint = true;
                }
                return;
            }
        }
    }
    let Some(f) = etat_fichier.fichier.as_mut() else {
        etat_fichier.plafond_atteint = true;
        return;
    };
    let taille_disque = f.metadata().ok().map_or(0, |m| m.len());
    let taille_courante = etat_fichier.octets_ecrits.max(taille_disque);

    let mut sortie = nettoyer_ligne_bouleau(ligne);
    sortie.push('\n');
    let taille_ligne = sortie.len() as u64;

    let mut avis = avis_plafond_bouleau(plafond);
    avis.push('\n');
    let taille_avis = avis.len() as u64;
    let limite_lignes = plafond.saturating_sub(taille_avis);

    if taille_courante.saturating_add(taille_ligne) > limite_lignes {
        if taille_courante.saturating_add(taille_avis) <= plafond
            && f.write_all(avis.as_bytes()).is_ok()
        {
            etat_fichier.octets_ecrits = taille_courante.saturating_add(taille_avis);
        } else {
            etat_fichier.octets_ecrits = f.metadata().ok().map_or(taille_courante, |m| m.len());
        }
        etat_fichier.plafond_atteint = true;
        etat_fichier.fichier = None;
        return;
    }
    if f.write_all(sortie.as_bytes()).is_ok() {
        etat_fichier.octets_ecrits = taille_courante.saturating_add(taille_ligne);
    } else {
        etat_fichier.octets_ecrits = f.metadata().ok().map_or(taille_courante, |m| m.len());
        etat_fichier.plafond_atteint = true;
        etat_fichier.fichier = None;
    }
}

/// Le journal du bouleau : toujours écrit au journal du mod (`serveur::journal`). Le fichier à part
/// `<instance>/logs/realistic_survival-bouleau.txt` n'est plus créé chez le joueur (constat C4) :
/// il ne s'écrit que si `REALISTIC_SURVIVAL_JOURNAL_BOULEAU` vaut `1`, `true` ou `oui`, remis à
/// zéro au démarrage et plafonné à 64 Kio.
pub(crate) fn rapport_bouleau(ligne: &str) {
    let propre = nettoyer_ligne_bouleau(ligne);
    super::serveur::journal(&format!("bouleau : {propre}"));
    if !fichier_bouleau_active() {
        return;
    }
    let mut garde = etat::verrou(&ETAT_FICHIER_BOULEAU);
    match DOSSIER_INSTANCE.get() {
        Some(dossier) => {
            let chemin = dossier.join(FICHIER_JOURNAL_BOULEAU);
            ecrire_fichier_bouleau_dans(&chemin, &propre, &mut garde, TAILLE_MAX_JOURNAL_BOULEAU);
        }
        None => {
            if garde.en_attente.is_none() {
                garde.en_attente = Some(propre);
            }
        }
    }
}

/// La poignée du résolveur du bouleau, rendue par le jeu à l'enregistrement.
pub static RESOLVEUR_BOULEAU: std::sync::OnceLock<mod_api::ColorResolver> = std::sync::OnceLock::new();

/// Les feuilles de bouleau, teintées par le mod (`register_block_tint_sources`) : dans le monde, la
/// couleur de leur biome par le résolveur du bouleau ; hors du monde, la teinte du jour.
pub struct TeinteBouleau;

impl mod_api::BlockTintSource for TeinteBouleau {
    fn color(&self, _state: &mod_api::BlockState, _metadata: &dyn mod_api::BlockMetadata) -> u32 {
        0xFF00_0000 | (TEINTE_BOULEAU.load(Ordering::Relaxed) & 0xFF_FFFF)
    }

    fn color_in_world(
        &self,
        state: &mod_api::BlockState,
        metadata: &dyn mod_api::BlockMetadata,
        level: &dyn mod_api::BlockAndTintGetter,
        pos: [i32; 3],
    ) -> u32 {
        match RESOLVEUR_BOULEAU.get() {
            Some(r) if FEUILLUS_ACTIFS.load(Ordering::Relaxed) => {
                let debut = std::time::Instant::now();
                let c = 0xFF00_0000 | (level.block_tint(pos, *r) & 0xFF_FFFF);
                COUT_FEUILLES.noter(debut);
                c
            }
            _ => self.color(state, metadata),
        }
    }
}

pub fn shaders(host: &dyn ClientHost, params: &mut [[f32; 4]; 8]) {
    let Some((v, r)) = ambiance_active() else {
        return;
    };
    let day_time = jour_client(host);
    let e = etalonnage(&v, &r, day_time);
    *params = ambiance::parametres_shader(&e, date_client(&v, day_time).position);
}

pub fn musique(host: &dyn ClientHost, couches: &mut Vec<MusicLayer>) {
    let Some((v, r)) = ambiance_active() else {
        return;
    };
    if !r.sons_ambiance {
        return;
    }
    let day_time = jour_client(host);
    let ecoute = Ecoute {
        sous_terre: v.sous_terre,
        abri: v.etat.abri,
        y: v.y,
        // Le souffle de la tempête reçue s'entend aussi (revue F1 de la troisième passe).
        vent_kmh: crate::jeu::vent::vent_du_hud(v.etat.vent),
        pluie: v.etat.meteo().ciel.pleut(),
    };
    for c in ambiance::couches(
        &date_client(&v, day_time),
        ambiance::ticks_vers_heure(day_time),
        v.famille,
        &ecoute,
    ) {
        couches.push(MusicLayer {
            sound: c.son,
            volume: c.volume,
        });
    }
}

pub fn enregistrer_hud(couches: &mut Vec<GuiLayer>) {
    couches.push(GuiLayer {
        id: COUCHE_HUD.into(),
        placement: GuiLayerPlacement::AboveAll,
    });
}

/// Le HUD tel que dessiné : voir `jeu::hud`.
pub fn dessiner_hud(host: &dyn ClientHost, layer: &str, draw: &mut dyn DrawContext) {
    if layer == COUCHE_HUD {
        super::hud::dessiner(host, draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::ambiance::{Essence, teinte_feuillus};
    use crate::domaine::saisons::date;

    fn couleurs() -> mod_api::BiomeColors {
        mod_api::BiomeColors { grass: 0xFF79_C05A, foliage: 0xFF59_AE30, dry_foliage: 0xFF7B_5334, water: 0xFF3F_76E4 }
    }

    /// Revue F10 : les couleurs selon la famille du biome.
    #[test]
    fn les_couleurs_suivent_la_famille_du_biome() {
        let r = Reglages::default();
        let automne = date(70, 0.25, 28);
        for biome in ["minecraft:nether_wastes", "minecraft:the_end", "minecraft:desert", "minecraft:ocean", "minecraft:badlands"] {
            let mut c = couleurs();
            colorer(biome, &mut c, &automne, Famille::Temperee, &r);
            assert_eq!(c, couleurs(), "{biome} garde ses couleurs");
        }
        // Forêt tempérée : le chêne suit la règle des feuillus, sans dilution (E1).
        let mut foret = couleurs();
        colorer("minecraft:forest", &mut foret, &automne, Famille::Temperee, &r);
        assert_eq!(foret.foliage & 0xFF_FFFF, teinte_feuillus(0x59AE30, Essence::Chene, &automne, 1.0, false));
        assert_eq!(foret.foliage >> 24, 0xFF, "l'alpha reste");
        // Jungle : l'ancienne règle, à moitié (F5) ; différente de la règle des feuillus.
        let mut jungle = couleurs();
        colorer("minecraft:jungle", &mut jungle, &automne, Famille::Tropicale, &r);
        assert_ne!(jungle.foliage, couleurs().foliage);
        assert_ne!(jungle.foliage & 0xFF_FFFF, teinte_feuillus(0x59AE30, Essence::Chene, &automne, 1.0, false));
        // Un biome d'un autre mod garde l'ancienne règle (F7).
        let mut autre = couleurs();
        colorer("unmod:sapiniere", &mut autre, &automne, Famille::Temperee, &r);
        assert_ne!(autre.foliage & 0xFF_FFFF, foret.foliage & 0xFF_FFFF);
        // Feuillus coupés (E9) : l'ancienne règle aussi.
        let sans = Reglages { feuillus: false, ..Reglages::default() };
        let mut coupe = couleurs();
        colorer("minecraft:forest", &mut coupe, &automne, Famille::Temperee, &sans);
        assert_eq!(coupe.foliage, autre.foliage);
    }

    /// Revue F6 : une rivière et une plage prennent la famille des terres autour du joueur ; les
    /// variantes gelées sont des terres froides.
    #[test]
    fn rivieres_et_plages_prennent_les_terres_du_joueur() {
        assert_eq!(famille_des_couleurs("minecraft:river", Famille::Temperee), Famille::Temperee);
        assert_eq!(famille_des_couleurs("minecraft:river", Famille::Aride), Famille::Aride);
        assert_eq!(famille_des_couleurs("minecraft:beach", Famille::Tropicale), Famille::Tropicale);
        assert_eq!(famille_des_couleurs("minecraft:river", Famille::Ocean), Famille::Ocean);
        assert_eq!(famille_des_couleurs("minecraft:ocean", Famille::Temperee), Famille::Ocean);
        for gele in ["minecraft:frozen_river", "minecraft:snowy_beach", "minecraft:stony_shore", "minecraft:taiga"] {
            assert_eq!(famille_des_couleurs(gele, Famille::Temperee), Famille::Froide, "{gele}");
        }
        assert_eq!(famille_des_couleurs("minecraft:forest", Famille::Aride), Famille::Temperee);
        // En hiver, le feuillage des berges d'une forêt brunit comme la forêt.
        let r = Reglages::default();
        let hiver = date(98, 0.25, 28);
        let (mut berge, mut foret) = (couleurs(), couleurs());
        colorer("minecraft:river", &mut berge, &hiver, Famille::Temperee, &r);
        colorer("minecraft:forest", &mut foret, &hiver, Famille::Temperee, &r);
        assert_eq!(berge.foliage, foret.foliage);
    }

    /// Revues F2, F3, F10 : le chêne et le bouleau suivent la même règle, chacun son essence ; un
    /// bouleau hors des feuillus garde la couleur du jeu.
    #[test]
    fn le_chene_et_le_bouleau_suivent_la_meme_regle() {
        let r = Reglages::default();
        for jour in [14, 42, 59, 70, 80, 98, 105] {
            let d = date(jour, 0.25, 28);
            let mut foret = couleurs();
            colorer("minecraft:forest", &mut foret, &d, Famille::Temperee, &r);
            assert_eq!(foret.foliage & 0xFF_FFFF, teinte_feuillus(0x59AE30, Essence::Chene, &d, 1.0, false), "chêne, jour {jour}");
            assert_eq!(teinte_bouleau("minecraft:forest", &d, Famille::Temperee), teinte_feuillus(BOULEAU_DU_JEU, Essence::Bouleau, &d, 1.0, false), "bouleau, jour {jour}");
        }
        let automne = date(70, 0.25, 28);
        let rouge = |c: u32| ((c >> 16) & 0xFF) as i32 - ((c >> 8) & 0xFF) as i32;
        assert!(rouge(teinte_bouleau("minecraft:birch_forest", &automne, Famille::Temperee)) > rouge(BOULEAU_DU_JEU));
        for ailleurs in ["minecraft:desert", "minecraft:jungle", "minecraft:savanna", "minecraft:nether_wastes", "unmod:foret"] {
            assert_eq!(teinte_bouleau(ailleurs, &automne, Famille::Temperee), BOULEAU_DU_JEU, "{ailleurs}");
        }
        assert_eq!(teinte_bouleau("minecraft:forest", &date(42, 0.25, 28), Famille::Temperee), BOULEAU_DU_JEU);
    }

    /// Contre-revue passe 5, AMP-M1 et P4-M2 : la pluie des tropiques et la brume du monde quitté
    /// ne passent pas au suivant.
    #[test]
    fn la_pluie_et_la_brume_s_oublient_en_quittant_le_monde() {
        PLUIE_TROPIQUES.store(0.8f32.to_bits(), Ordering::Relaxed);
        POIDS_TROPIQUES.store(1.0f32.to_bits(), Ordering::Relaxed);
        ORAGE_MONDE.store(1.0f32.to_bits(), Ordering::Relaxed);
        JOUR_DU_CIEL.store(42, Ordering::Relaxed);
        BRUME_AFFICHEE.store(0.9f32.to_bits(), Ordering::Relaxed);
        oublier_la_pluie_et_la_brume();
        assert_eq!(f32::from_bits(PLUIE_TROPIQUES.load(Ordering::Relaxed)), 0.0);
        assert_eq!(f32::from_bits(POIDS_TROPIQUES.load(Ordering::Relaxed)), 0.0);
        assert_eq!(f32::from_bits(ORAGE_MONDE.load(Ordering::Relaxed)), 0.0);
        assert_eq!(JOUR_DU_CIEL.load(Ordering::Relaxed), i64::MIN);
        assert_eq!(brume_courante(), 0.0);
    }

    /// Revues F1, E10, S1 : le bouleau reprend la couleur du jeu en quittant le monde.
    #[test]
    fn le_bouleau_reprend_sa_couleur_en_quittant_le_monde() {
        poser_les_feuillus(Some((70, 28, Famille::Temperee)));
        assert!(FEUILLUS_ACTIFS.load(Ordering::Relaxed));
        assert_ne!(TEINTE_BOULEAU.load(Ordering::Relaxed), BOULEAU_DU_JEU);
        oublier_les_couleurs();
        assert!(!FEUILLUS_ACTIFS.load(Ordering::Relaxed));
        assert_eq!(TEINTE_BOULEAU.load(Ordering::Relaxed), BOULEAU_DU_JEU);
        let r = BouleauDuBiome;
        let info = mod_api::ResolverBiome { temperature: 0.7, downfall: 0.8, colors: couleurs() };
        assert_eq!(mod_api::BiomeColorResolver::color(&r, "minecraft:forest", &info, 0.0, 0.0), BOULEAU_DU_JEU);
    }

    /// Revues S6, F10 : sans les saisons du serveur, ni l'état reçu, ni intensité, rien n'agit.
    #[test]
    fn les_couleurs_n_agissent_qu_avec_les_saisons_du_serveur() {
        let r = Reglages::default();
        let mut v = VueClient { pret: true, ..VueClient::default() };
        v.etat.tropiques = etat::SAISONS_DU_SERVEUR;
        assert!(couleurs_actives(&v, &r));
        v.etat.tropiques = 0;
        assert!(!couleurs_actives(&v, &r), "saisons coupées sur le serveur");
        v.etat.tropiques = etat::SAISONS_DU_SERVEUR;
        assert!(!couleurs_actives(&v, &Reglages { intensite_ambiance: 0.0, ..Reglages::default() }));
        assert!(!couleurs_actives(&v, &Reglages { intensite_ambiance: f32::NAN, ..Reglages::default() }));
        let mut sans_ambiance = Reglages::default();
        sans_ambiance.modules.ambiance = false;
        assert!(!couleurs_actives(&v, &sans_ambiance));
        v.pret = false;
        assert!(!couleurs_actives(&v, &r));
    }

    /// Constat C4 (revue-portage-13) : le fichier de diagnostic du bouleau reste éteint chez le
    /// joueur et n'est activé que sur valeur explicite de `REALISTIC_SURVIVAL_JOURNAL_BOULEAU`.
    #[test]
    fn le_fichier_bouleau_ne_s_active_qu_en_mode_essai() {
        for off_connu in [None, Some(""), Some("0"), Some("false"), Some("non")] {
            assert_eq!(evaluer_var_bouleau(off_connu), (false, false), "{off_connu:?}");
        }
        for inconnu in [Some("2"), Some("oui!"), Some("yes")] {
            assert_eq!(evaluer_var_bouleau(inconnu), (false, true), "{inconnu:?}");
        }
        for on in [Some("1"), Some(" 1 "), Some("true"), Some("TRUE"), Some("oui"), Some("Oui")] {
            assert_eq!(evaluer_var_bouleau(on), (true, false), "{on:?}");
        }
    }

    struct DossierTemporaire(std::path::PathBuf);
    impl DossierTemporaire {
        fn creer(prefixe: &str) -> Self {
            static COMPTEUR: AtomicU64 = AtomicU64::new(0);
            let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!(
                "rs_{prefixe}_{}_{}_{}",
                std::process::id(),
                n,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir_all(&p).unwrap();
            DossierTemporaire(p)
        }
    }
    impl Drop for DossierTemporaire {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Constat C4 : en mode d'essai, le fichier du bouleau est remis à zéro au démarrage, nettoie
    /// les sauts de ligne et s'arrête net au plafond de taille (avis compris).
    #[test]
    fn le_fichier_bouleau_est_remis_a_zero_et_plafonne() {
        let base = DossierTemporaire::creer("bouleau_nominal");
        let chemin = base.0.join("realistic_survival-bouleau.txt");
        // Ancien résidu d'une session précédente : doit être écrasé à la première écriture.
        std::fs::write(&chemin, "ancien contenu qui doit disparaitre\n").unwrap();

        let mut st = EtatFichierBouleau::new();
        let plafond = 130;
        ecrire_fichier_bouleau_dans(&chemin, "ligne 1\navec saut", &mut st, plafond);
        ecrire_fichier_bouleau_dans(&chemin, "ligne 2", &mut st, plafond);
        // Cette écriture dépasse le plafond de 130 octets : écrit l'avis une fois puis coupe.
        ecrire_fichier_bouleau_dans(&chemin, "ligne 3 tres longue qui depasse largement le plafond", &mut st, plafond);
        let taille_au_plafond = std::fs::metadata(&chemin).unwrap().len();
        assert!(taille_au_plafond <= plafond, "taille {taille_au_plafond} > plafond {plafond}");
        assert_eq!(st.octets_ecrits, taille_au_plafond);
        ecrire_fichier_bouleau_dans(&chemin, "ligne 4 ignoree", &mut st, plafond);
        assert_eq!(std::fs::metadata(&chemin).unwrap().len(), taille_au_plafond);

        let contenu = std::fs::read_to_string(&chemin).unwrap();
        assert!(!contenu.contains("ancien contenu"));
        assert!(contenu.contains("ligne 1 avec saut\n"));
        assert!(contenu.contains("ligne 2\n"));
        assert!(!contenu.contains("ligne 3"));
        assert!(contenu.contains(&avis_plafond_bouleau(plafond)));
        assert!(!contenu.contains("ligne 4 ignoree"));
        assert!(st.plafond_atteint);
        assert!(st.fichier.is_none());
    }

    /// Revues F1/F3/C1/C4/C6 : plafonds extrêmes (0, inférieur à l'avis, UTF-8 multi-octets),
    /// nettoyage des caractères de contrôle, refus d'un répertoire et reprise après dossier absent.
    #[test]
    fn le_fichier_bouleau_respecte_les_bornes_et_gardes_de_securite() {
        let base = DossierTemporaire::creer("bouleau_gardes");

        // 1. Plafond 0 et plafond < taille de l'avis : jamais dépassés.
        for plafond in [0u64, 20u64] {
            let p = base.0.join(format!("plafond_{plafond}.txt"));
            let mut st = EtatFichierBouleau::new();
            ecrire_fichier_bouleau_dans(&p, "première ligne UTF-8 — éàü", &mut st, plafond);
            let len = std::fs::metadata(&p).unwrap().len();
            assert!(len <= plafond, "plafond {plafond} dépassé : {len}");
            assert_eq!(st.octets_ecrits, len);
            assert!(st.plafond_atteint);
            assert!(st.fichier.is_none());
        }

        // 2. Nettoyage complet des caractères de contrôle (ANSI, NUL, CR/LF, séparateurs Unicode).
        let sale = "a\r\nb\x1b[31m\0c\u{2028}d\u{2029}é";
        let propre = nettoyer_ligne_bouleau(sale);
        assert!(!propre.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')));
        assert_eq!(propre, "a  b [31m c d é");

        // 3. Cible qui est un répertoire : refusée net (pas de panique, plafond_atteint = true).
        let rep = base.0.join("faux_fichier_dir");
        std::fs::create_dir(&rep).unwrap();
        let mut st_dir = EtatFichierBouleau::new();
        ecrire_fichier_bouleau_dans(&rep, "test", &mut st_dir, 1024);
        assert!(rep.is_dir());
        assert!(!st_dir.initialise);
        assert!(st_dir.plafond_atteint);

        // 4. Dossier parent absent -> initialise reste false ; dès qu'il existe, tronque un ancien fichier.
        let sous = base.0.join("logs_tardifs");
        let cible = sous.join("bouleau.txt");
        let mut st_reprise = EtatFichierBouleau::new();
        ecrire_fichier_bouleau_dans(&cible, "avant creation", &mut st_reprise, 512);
        assert!(!st_reprise.initialise);
        assert!(!st_reprise.plafond_atteint);
        assert!(!sous.exists());

        std::fs::create_dir(&sous).unwrap();
        std::fs::write(&cible, "vieux reliquat\n").unwrap();
        ecrire_fichier_bouleau_dans(&cible, "ligne fraîche — é", &mut st_reprise, 512);
        assert!(st_reprise.initialise);
        st_reprise.fichier = None;
        let relu = std::fs::read_to_string(&cible).unwrap();
        assert_eq!(relu, "ligne fraîche — é\n");
    }
}
