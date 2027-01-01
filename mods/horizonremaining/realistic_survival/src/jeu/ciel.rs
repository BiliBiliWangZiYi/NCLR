//! Côté client : le soleil, la lune et les étoiles dessinés par le mod (jour des saisons).
//!
//! Le jeu dessine toujours le soleil au zénith à midi et fait tourner le ciel autour d'un axe
//! est-ouest (latitude 0). Le mod déclare au lancement du client un pack de ressources visible,
//! « Realistic Survival : astres » (`add_pack_finders` dans `lib.rs`), qui rend transparentes les
//! images du soleil et de la lune du jeu ; il annule le dessin des étoiles du jeu (`render_stars`)
//! et dessine les siens au stade `AfterSky` de `render_level_stage` : des carrés unis, placés par
//! `domaine::jour` d'après le ciel du jour que le serveur envoie (D5 de la revue).
//!
//! Quand le mod ne dessine pas (réglage `astres_du_mod`, ARCHITECTURE.md R22) :
//! - `astres_du_mod = "non"`, ou jour des saisons coupé au lancement du client : le pack n'est pas
//!   déclaré, le ciel est celui du jeu ;
//! - hors de l'Overworld, dans la lave ou la neige poudreuse, sous Cécité ou Obscurité ;
//! - `astres_du_mod = "auto"` et un pack de shaders choisi (`pickedShaderPack` du fichier
//!   `horizon-graphics.txt` de l'instance : le crochet `shader_params`, qui devait le dire, est
//!   appelé à chaque image même sans pack, vu en jeu le 16/12/2026) : le pack de shaders dessine son
//!   ciel (son soleil reste au zénith), un message le dit une fois ;
//! - `astres_du_mod = "auto"` et un autre pack de ressources fournit le soleil au-dessus de celui du mod :
//!   rien n'est dessiné, pour ne pas montrer deux soleils.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use mod_api::{ClientHost, RenderLevelStage, WorldDepth, WorldQuad, WorldRenderView};

use crate::domaine::jour::{self, CielDuJour, ReglageJour};
use crate::domaine::meteo::Hasard;
use crate::domaine::reglages::Astres;
use crate::jeu::etat;

/// Distance des astres à la caméra, en blocs (celle du jeu).
const RAYON: f64 = 100.0;
/// Demi-côté du disque du soleil, et de la lune (même taille, E3).
const DISQUE: f64 = 7.0;
/// Halo du soleil : demi-côtés et opacités, du plus large au plus serré (dégradé, E3).
const HALO: [(f64, u32); 7] = [(22.0, 0x05), (19.0, 0x08), (16.5, 0x0C), (14.0, 0x12), (12.0, 0x1A), (10.0, 0x26), (8.5, 0x38)];
/// Cases sur le diamètre de la lune (dessin à gros pixels, comme le jeu).
const CASES_LUNE: usize = 11;
/// Les mers de la lune, carte fixe vue de la Terre (E4) : `m` une mer, ligne du haut en premier.
const MERS: [&str; CASES_LUNE] = [
    "...........",
    "....mm.....",
    "..mmmm.m...",
    "..mmm..mm..",
    "...m...mm..",
    "......m....",
    "...........",
    "....mmm....",
    "...mmmm.m..",
    ".....m.....",
    "...........",
];
/// Étoiles tirées une fois pour toutes (graine fixe : le même ciel pour tous).
const NOMBRE_ETOILES: usize = 1_000;
/// Opacité des étoiles les plus vives (E10).
const ETOILES_MAX: f32 = 0.8;
/// Le soleil du jeu (image gagnante, à comparer à celle du pack du mod).
const IMAGE_SOLEIL: &str = "minecraft:textures/environment/celestial/sun.png";
const SOLEIL_DU_PACK: &[u8] = include_bytes!(
    "../../assets/realistic_survival/resourcepacks/astres/assets/minecraft/textures/environment/celestial/sun.png"
);
/// Le fichier de l'instance où Horizon garde le pack de shaders choisi.
const GRAPHISMES: &str = "horizon-graphics.txt";

/// Le mod dessine le ciel de cette image : les étoiles du jeu sont alors annulées.
static CIEL_DU_MOD: AtomicBool = AtomicBool::new(false);
/// Niveau de pluie dessiné (bits d'un `f32`), retenu par `sky_environment`.
static PLUIE: AtomicU32 = AtomicU32::new(0);
/// Le pack « astres » a été déclaré au lancement du client.
static PACK_DECLARE: AtomicBool = AtomicBool::new(false);
/// Le dessin est empêché pour cette image, d'après le tic client (dimension, effets, soleil d'un
/// autre pack) ou le brouillard (lave, neige poudreuse).
static EMPECHE_TIC: AtomicBool = AtomicBool::new(true);
static EMPECHE_BROUILLARD: AtomicBool = AtomicBool::new(false);
/// Numéro de l'image, et un pack de shaders choisi (relu toutes les 10 s).
static IMAGE: AtomicU32 = AtomicU32::new(0);
static SHADERS: AtomicBool = AtomicBool::new(false);
/// Éclat des étoiles du jeu pour une image : (image << 32) | bits de l'éclat (`render_stars`).
static ETOILES_DU_JEU: AtomicU64 = AtomicU64::new(0);
/// Messages et erreurs écrits une fois.
static SHADERS_DITS: AtomicBool = AtomicBool::new(false);
static SHADERS_A_DIRE: AtomicBool = AtomicBool::new(false);
static ERREUR_ECRITE: AtomicBool = AtomicBool::new(false);
static PACK_ECRIT: AtomicBool = AtomicBool::new(false);

/// Ce qu'il faut garder d'une image à l'autre : le ciel du jour et du lendemain (recalculés quand le
/// jour ou le réglage change), et le tampon des carrés (S10).
struct Memoire {
    cle: Option<(i64, ReglageJour)>,
    aujourdhui: CielDuJour,
    demain: CielDuJour,
    quads: Vec<WorldQuad>,
}

static MEMOIRE: Mutex<Memoire> = Mutex::new(Memoire {
    cle: None,
    aujourdhui: CielDuJour::DU_JEU,
    demain: CielDuJour::DU_JEU,
    quads: Vec::new(),
});

/// Faut-il déclarer le pack « astres » au lancement du client (D6) ?
pub fn pack_a_declarer() -> bool {
    let r = etat::reglages();
    let oui = r.modules.jour_des_saisons() && r.astres != Astres::Non;
    PACK_DECLARE.store(oui, Ordering::Relaxed);
    oui
}

/// Retient la pluie que le jeu va dessiner : elle voile le soleil, la lune et les étoiles.
pub fn retenir_pluie(rain: f32) {
    let r = if rain.is_finite() { rain.clamp(0.0, 1.0) } else { 0.0 };
    PLUIE.store(r.to_bits(), Ordering::Relaxed);
}

/// Retient le brouillard de l'image : dans la lave ou la neige poudreuse, rien ne se dessine (E6).
pub fn retenir_brouillard(fog: mod_api::client::fog::FogType) {
    use mod_api::client::fog::FogType;
    EMPECHE_BROUILLARD.store(matches!(fog, FogType::Lava | FogType::PowderSnow), Ordering::Relaxed);
}

/// Un pack de shaders est-il choisi, d'après le texte de `horizon-graphics.txt` (ligne
/// `pickedShaderPack: <nom>`, vide sans pack) ?
pub fn pack_de_shaders_choisi(texte: &str) -> bool {
    texte
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pickedShaderPack:"))
        .any(|nom| !nom.trim().is_empty())
}

/// Les étoiles du jeu sont-elles à annuler (`render_stars`) ? Retient leur éclat (E10).
pub fn etoiles_du_jeu(brightness: f32) -> bool {
    let b = if brightness.is_finite() { brightness.clamp(0.0, 1.0) } else { 0.0 };
    let image = IMAGE.load(Ordering::Relaxed).wrapping_add(1) as u64;
    ETOILES_DU_JEU.store((image << 32) | b.to_bits() as u64, Ordering::Relaxed);
    CIEL_DU_MOD.load(Ordering::Relaxed)
}

/// Un verrou repris même empoisonné, et dés-empoisonné : une panique passée ne laisse pas un
/// état qu'aucune purge n'atteint (contre-revue passe 5, JOUR-M2).
fn prendre<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| {
        m.clear_poison();
        e.into_inner()
    })
}

/// Le client change de dimension : rien de l'ancien ciel ne reste (D6).
pub fn oublier() {
    CIEL_DU_MOD.store(false, Ordering::Relaxed);
    PLUIE.store(0, Ordering::Relaxed);
    EMPECHE_TIC.store(true, Ordering::Relaxed);
    EMPECHE_BROUILLARD.store(false, Ordering::Relaxed);
    let mut m = prendre(&MEMOIRE);
    m.cle = None;
    m.quads.clear();
}

/// Tics du client depuis l'entrée dans le monde (relecture du pack toutes les 10 s), soleil du pack
/// du mod gagnant, dimension du joueur : remis à neuf en quittant le monde.
static TICS: AtomicU32 = AtomicU32::new(0);
static SOLEIL_MASQUE: AtomicBool = AtomicBool::new(true);
static DIMENSION: Mutex<String> = Mutex::new(String::new());

/// Le client quitte le monde : en plus du ciel, la détection du pack repart au premier tic du monde
/// suivant (un pack de shaders ou de ressources changé au menu se relit tout de suite) et l'éclat des
/// étoiles du jeu s'oublie (contre-revue passe 5, JOUR-M2).
pub fn quitter_le_monde() {
    oublier();
    TICS.store(0, Ordering::Relaxed);
    SOLEIL_MASQUE.store(true, Ordering::Relaxed);
    ETOILES_DU_JEU.store(0, Ordering::Relaxed);
    prendre(&DIMENSION).clear();
}

/// Chaque tic client : ce qui empêche de dessiner (dimension, Cécité, Obscurité, soleil d'un autre
/// pack), et le message unique d'un pack de shaders.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(joueur) = host.local_player() else {
        EMPECHE_TIC.store(true, Ordering::Relaxed);
        return;
    };
    let dimension = joueur.level(host).and_then(|l| l.dimension().id(host)).unwrap_or_default();
    {
        let mut d = prendre(&DIMENSION);
        if *d != dimension {
            if !d.is_empty() {
                oublier();
            }
            *d = dimension.clone();
        }
    }
    let effets = mod_api::LivingRef::new(joueur.entity()).effects(host).unwrap_or_default();
    let aveugle = effets.iter().any(|e| {
        matches!(e.id.id(host).as_str(), "minecraft:blindness" | "minecraft:darkness")
    });
    let r = etat::reglages();
    // Le soleil gagnant est-il celui du pack du mod ? Relu toutes les 10 s (un pack déplacé).
    if r.astres == Astres::Auto && TICS.fetch_add(1, Ordering::Relaxed).is_multiple_of(200) {
        let texte = std::fs::read_to_string(host.instance_dir().join(GRAPHISMES)).unwrap_or_default();
        let shaders = pack_de_shaders_choisi(&texte);
        if shaders && !SHADERS.swap(true, Ordering::Relaxed) && !SHADERS_DITS.swap(true, Ordering::Relaxed) {
            SHADERS_A_DIRE.store(true, Ordering::Relaxed);
        }
        SHADERS.store(shaders, Ordering::Relaxed);
        let masque = soleil_masque(host);
        if !masque && !PACK_ECRIT.swap(true, Ordering::Relaxed) {
            crate::jeu::serveur::journal(
                "astres : un pack de ressources fournit le soleil au-dessus du pack « Realistic Survival : astres » ; \
                 le mod ne dessine pas le ciel (placez son pack au-dessus, ou astres_du_mod = \"oui\")",
            );
        }
        SOLEIL_MASQUE.store(masque, Ordering::Relaxed);
    }
    let masque = r.astres == Astres::Oui || SOLEIL_MASQUE.load(Ordering::Relaxed);
    EMPECHE_TIC.store(
        dimension != crate::jeu::lecture::OVERWORLD || aveugle || !masque,
        Ordering::Relaxed,
    );
    if SHADERS_A_DIRE.swap(false, Ordering::Relaxed) {
        let _ = host.chat_line(crate::jeu::eau::message("jour_shaders", vec![]));
    }
}

/// L'image du soleil qui gagne est-elle celle (transparente) du pack du mod ? Sans réponse de l'hôte,
/// on le suppose.
fn soleil_masque(host: &dyn ClientHost) -> bool {
    let Ok(id) = mod_api::Identifier::parse(IMAGE_SOLEIL) else { return true };
    match host.resource(mod_api::PackType::ClientResources, &id) {
        Some(octets) => octets == SOLEIL_DU_PACK,
        None => true,
    }
}

/// Dessine le soleil, la lune et les étoiles au stade `AfterSky`.
pub fn dessiner(host: &dyn ClientHost, stage: RenderLevelStage, view: &WorldRenderView, draw: &mut dyn mod_api::WorldDrawContext) {
    if stage != RenderLevelStage::AfterSky {
        return;
    }
    let image = IMAGE.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let r = etat::reglages();
    let shaders = SHADERS.load(Ordering::Relaxed);
    // Tant que la vue n'est pas prête, le mod ne dessine rien : les étoiles du jeu restent
    // (contre-revue passe 5, JOUR-m4).
    let v = etat::vue_client();
    let dessine = PACK_DECLARE.load(Ordering::Relaxed)
        && !EMPECHE_TIC.load(Ordering::Relaxed)
        && !(shaders && r.astres == Astres::Auto)
        && v.pret;
    CIEL_DU_MOD.store(dessine, Ordering::Relaxed);
    if !dessine || EMPECHE_BROUILLARD.load(Ordering::Relaxed) {
        return;
    }
    let day_time = crate::jeu::client::jour_client(host);
    let reglage = v.etat.reglage_jour();
    let jour = jour::jour_de(day_time).saturating_add(v.etat.decalage);
    let pluie = f32::from_bits(PLUIE.load(Ordering::Relaxed));
    let voile = crate::jeu::client::brume_courante();
    let mot = ETOILES_DU_JEU.load(Ordering::Relaxed);
    let du_jeu = if (mot >> 32) as u32 == image { f32::from_bits(mot as u32) } else { 0.0 };
    let mut m = prendre(&MEMOIRE);
    if m.cle != Some((jour, reglage)) {
        m.aujourdhui = CielDuJour::du_jour(jour, &reglage);
        m.demain = CielDuJour::du_jour(jour.saturating_add(1), &reglage);
        m.cle = Some((jour, reglage));
    }
    let (ciel, heure) = m.aujourdhui.dessine(&m.demain, day_time);
    let mut quads = std::mem::take(&mut m.quads);
    quads.clear();
    let voiles = Voiles { pluie, brume: voile, etoiles_du_jeu: du_jeu };
    astres(&mut quads, &ciel, heure, jour::jours_de_lune(day_time), voiles, view.camera);
    if !quads.is_empty()
        && let Err(e) = draw.quads(&quads)
        && !ERREUR_ECRITE.swap(true, Ordering::Relaxed)
    {
        crate::jeu::serveur::journal(&format!("astres : dessin refusé ({e:?}) ; écrit une seule fois"));
    }
    m.quads = quads;
}

/// Ce qui voile les astres : pluie (0 à 1), brume d'hiver (0 à 1), et l'éclat des étoiles du jeu.
#[derive(Clone, Copy, Debug, Default)]
struct Voiles {
    pluie: f32,
    brume: f32,
    etoiles_du_jeu: f32,
}

/// Les carrés du ciel à l'heure d'horloge `heure` (ciel et heure déjà glissés pour la nuit), autour
/// de `camera`. Fonction sans hôte, testée.
fn astres(quads: &mut Vec<WorldQuad>, ciel: &CielDuJour, heure: f32, jours_lune: f64, v: Voiles, camera: [f64; 3]) {
    let soleil = ciel.soleil(heure);
    let hauteur = soleil[1].clamp(-1.0, 1.0).asin().to_degrees();
    let net = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
    // La brume voile jusqu'aux trois quarts (E5).
    let clair = (1.0 - net(v.pluie)) * (1.0 - 0.75 * net(v.brume));
    let pole = ciel.pole();
    // Étoiles, derrière tout le reste : la règle du mod, ou l'obscurité du ciel du jeu (E10). Le jeu
    // ne connaît ni la brume d'hiver ni la pluie du mod : le voile vaut pour les deux éclats
    // (contre-revue passe 5, JOUR-M1).
    let eclat = jour::eclat_etoiles(hauteur).max(net(v.etoiles_du_jeu)) * clair * ETOILES_MAX;
    if eclat > 0.01 {
        let repere = ciel.repere_etoiles(heure);
        for e in etoiles() {
            let d = repere.direction(e.position);
            if d[1] < -0.05 {
                continue;
            }
            let a = (eclat * e.eclat * 255.0) as u32;
            if a == 0 {
                continue;
            }
            let (u, w) = axes(d, pole);
            quads.push(carre(camera, d, (u, w), e.taille, (a << 24) | 0x00FF_FFFF, (0.0, 0.0)));
        }
    }
    if clair <= 0.0 {
        return;
    }
    // Lune : visible au-dessus de l'horizon, plus pâle de jour.
    let lune = ciel.lune(heure, jours_lune);
    if lune[1] > -0.1 {
        let nuit = ((-hauteur + 4.0) / 10.0).clamp(0.0, 1.0);
        lune_en_cases(quads, camera, lune, soleil, clair * (0.45 + 0.55 * nuit));
    }
    // Soleil : un halo en dégradé, puis le disque, plus orangé près de l'horizon.
    if soleil[1] > -0.1 {
        let bas = ((12.0 - hauteur) / 12.0).clamp(0.0, 1.0);
        let couleur = melanger(0x00FF_FBE6, 0x00FF_A858, bas);
        let reperes = axes(soleil, HAUT);
        for (taille, alpha) in HALO {
            let a = (alpha as f32 * clair) as u32;
            quads.push(carre(camera, soleil, reperes, taille, (a << 24) | couleur, (0.0, 0.0)));
        }
        let a = (255.0 * clair) as u32;
        quads.push(carre(camera, soleil, reperes, DISQUE, (a << 24) | couleur, (0.0, 0.0)));
    }
}

/// Une étoile tirée : direction fixe du ciel (`jour::equatoriale`), demi-côté, éclat (0 à 1).
struct Etoile {
    position: [f64; 3],
    taille: f64,
    eclat: f32,
}

fn etoiles() -> &'static [Etoile] {
    static ETOILES: OnceLock<Vec<Etoile>> = OnceLock::new();
    ETOILES.get_or_init(|| {
        let mut h = Hasard::new(10_842);
        (0..NOMBRE_ETOILES)
            .map(|_| {
                // Réparties également sur la sphère.
                let sin_d = h.entre(-1.0, 1.0);
                let ad = h.fraction() as f64 * std::f64::consts::TAU;
                let grandeur = h.fraction();
                Etoile {
                    position: jour::equatoriale(ad, sin_d.asin().to_degrees()),
                    taille: 0.12 + 0.16 * (grandeur * grandeur) as f64,
                    eclat: 0.35 + 0.65 * grandeur,
                }
            })
            .collect()
    })
}

/// La verticale du lieu : le soleil et la lune gardent un bord parallèle à l'horizon (alignés sur
/// leur course, ils tourneraient en losange au lever et au coucher, la course étant inclinée).
const HAUT: [f32; 3] = [0.0, 1.0, 0.0];

/// Deux axes perpendiculaires à `d`, le premier perpendiculaire aussi à `axe` (le pôle pour les
/// étoiles, la verticale pour le soleil et la lune).
fn axes(d: [f32; 3], axe: [f32; 3]) -> ([f64; 3], [f64; 3]) {
    let d = d.map(f64::from);
    let p = axe.map(f64::from);
    let mut u = produit(p, d);
    if norme(u) < 1e-3 {
        u = produit([1.0, 0.0, 0.0], d);
    }
    let u = unitaire(u);
    let w = unitaire(produit(d, u));
    (u, w)
}

/// Un carré de demi-côté `taille` centré sur la direction `d`, décalé de `decalage` blocs le long
/// des axes `(u, w)` (cases de la lune).
fn carre(camera: [f64; 3], d: [f32; 3], (u, w): ([f64; 3], [f64; 3]), taille: f64, couleur: u32, decalage: (f64, f64)) -> WorldQuad {
    let c = [0, 1, 2].map(|i| camera[i] + d[i] as f64 * RAYON + (u[i] * decalage.0 + w[i] * decalage.1));
    let coin = |a: f64, b: f64| [0, 1, 2].map(|i| c[i] + (u[i] * a + w[i] * b) * taille);
    WorldQuad::new([coin(-1.0, 1.0), coin(-1.0, -1.0), coin(1.0, -1.0), coin(1.0, 1.0)], couleur, WorldDepth::Tested)
}

/// La lune en cases : éclairées du côté du soleil (la phase se voit d'elle-même), mers d'après la
/// carte fixe, la part sombre à peine visible.
fn lune_en_cases(quads: &mut Vec<WorldQuad>, camera: [f64; 3], d: [f32; 3], soleil: [f32; 3], alpha: f32) {
    let (u, w) = axes(d, HAUT);
    let s = soleil.map(f64::from);
    let df = d.map(f64::from);
    let pas = 2.0 / CASES_LUNE as f64;
    let demi = DISQUE * pas / 2.0;
    for (ligne, cases) in MERS.iter().enumerate() {
        for (i, case) in cases.bytes().enumerate() {
            let x = -1.0 + pas * (i as f64 + 0.5);
            let y = 1.0 - pas * (ligne as f64 + 0.5);
            let r2 = x * x + y * y;
            if r2 > 1.0 {
                continue;
            }
            let z = (1.0 - r2).sqrt();
            // Normale de la surface vue : vers la caméra (-d).
            let n = [0, 1, 2].map(|k| u[k] * x + w[k] * y - df[k] * z);
            let lumiere: f64 = (0..3).map(|k| n[k] * s[k]).sum();
            let (couleur, a) = if lumiere > 0.0 {
                (if case == b'm' { 0xC0C0B8 } else { 0xEDEDE4 }, alpha)
            } else {
                (0x8890A8, alpha * 0.12)
            };
            let a = (a.clamp(0.0, 1.0) * 255.0) as u32;
            if a == 0 {
                continue;
            }
            quads.push(carre(camera, d, (u, w), demi, (a << 24) | couleur, (x * DISQUE, y * DISQUE)));
        }
    }
}

fn melanger(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let canal = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32) << s
    };
    canal(16) | canal(8) | canal(0)
}

fn produit(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norme(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn unitaire(a: [f64; 3]) -> [f64; 3] {
    let n = norme(a).max(1e-12);
    a.map(|x| x / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VRAI: ReglageJour = ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };

    fn centre(q: &WorldQuad) -> [f64; 3] {
        [0, 1, 2].map(|i| q.corners.iter().map(|c| c[i]).sum::<f64>() / 4.0)
    }

    fn dessin(c: &CielDuJour, day_time: i64, v: Voiles) -> Vec<WorldQuad> {
        let mut q = Vec::new();
        astres(&mut q, c, c.heure_horloge(day_time), jour::jours_de_lune(day_time), v, [0.0; 3]);
        q
    }

    #[test]
    fn le_pack_de_shaders_se_lit_dans_les_graphismes_de_l_instance() {
        assert!(!pack_de_shaders_choisi("renderDistance: 12\npickedShaderPack: \n"));
        assert!(!pack_de_shaders_choisi(""));
        assert!(pack_de_shaders_choisi("pickedShaderPack: Lumiere v2\r\nautre: 1"));
    }

    #[test]
    fn le_soleil_de_midi_est_bas_l_hiver_et_haut_l_ete() {
        let hiver = CielDuJour::du_jour(98, &VRAI);
        let ete = CielDuJour::du_jour(42, &VRAI);
        let midi = |c: &CielDuJour| {
            let q = dessin(c, 98 * 24_000 + 6_000, Voiles::default());
            // Le dernier carré est le disque du soleil.
            let p = centre(q.last().expect("un soleil"));
            (p[1] / RAYON).asin().to_degrees()
        };
        assert!((midi(&hiver) - 20.6).abs() < 1.0, "{}", midi(&hiver));
        assert!((midi(&ete) - 67.4).abs() < 1.0, "{}", midi(&ete));
    }

    #[test]
    fn la_nuit_les_etoiles_et_la_lune_le_jour_aucune_etoile() {
        let c = CielDuJour::du_jour(98, &VRAI);
        let nuit = dessin(&c, 98 * 24_000 + 18_000, Voiles::default());
        assert!(nuit.len() > 300, "{}", nuit.len());
        let jour = dessin(&c, 98 * 24_000 + 6_000, Voiles::default());
        assert!(jour.len() < 150, "{}", jour.len());
        // Sous la pluie forte, rien.
        assert!(dessin(&c, 98 * 24_000 + 18_000, Voiles { pluie: 1.0, ..Voiles::default() }).is_empty());
        // Opacité des étoiles au plus 0,8.
        let max = nuit.iter().filter(|q| q.color & 0xFF_FFFF == 0xFF_FFFF).map(|q| q.color >> 24).max();
        assert!(max.is_some_and(|a| a <= 204), "{max:?}");
    }

    #[test]
    fn la_brume_voile_et_les_etoiles_du_jeu_comptent() {
        let c = CielDuJour::du_jour(98, &VRAI);
        let alpha = |q: &[WorldQuad]| q.iter().map(|q| (q.color >> 24) as u64).sum::<u64>();
        let nette = dessin(&c, 98 * 24_000 + 18_000, Voiles::default());
        let voilee = dessin(&c, 98 * 24_000 + 18_000, Voiles { brume: 1.0, ..Voiles::default() });
        assert!(alpha(&voilee) * 3 < alpha(&nette) * 2);
        // Au crépuscule, quand le ciel du jeu est déjà noir, ses étoiles l'emportent.
        let soir = 98 * 24_000 + 12_300;
        let seules = alpha(&dessin(&c, soir, Voiles::default()));
        let avec = alpha(&dessin(&c, soir, Voiles { etoiles_du_jeu: 1.0, ..Voiles::default() }));
        assert!(avec > seules * 2, "{seules} puis {avec}");
        // Contre-revue passe 5, JOUR-M1 : la brume voile aussi les étoiles du jeu.
        let brume_et_jeu = alpha(&dessin(&c, soir, Voiles { etoiles_du_jeu: 1.0, brume: 1.0, ..Voiles::default() }));
        assert!(brume_et_jeu * 3 < avec * 2, "{avec} puis {brume_et_jeu} sous la brume");
    }

    #[test]
    fn le_soleil_a_un_halo_en_degrade_et_la_lune_sa_taille() {
        let c = CielDuJour::du_jeu();
        let q = dessin(&c, 6_000, Voiles::default());
        let soleil: Vec<&WorldQuad> = q.iter().rev().take(HALO.len() + 1).collect();
        let cote = |q: &WorldQuad| ((0..3).map(|i| (q.corners[0][i] - q.corners[1][i]).powi(2)).sum::<f64>()).sqrt();
        assert!((cote(soleil[0]) - 2.0 * DISQUE).abs() < 1e-6);
        for paire in soleil.windows(2) {
            assert!(cote(paire[1]) > cote(paire[0]), "du disque vers le large");
            assert!(paire[1].color >> 24 < paire[0].color >> 24, "de plus en plus pâle");
        }
        // Pleine lune à minuit : son diamètre est celui du soleil.
        let mut l = Vec::new();
        let d = c.lune(0.0, 0.0);
        lune_en_cases(&mut l, [0.0; 3], d, c.soleil(0.0), 1.0);
        let xs: Vec<f64> = l.iter().flat_map(|q| q.corners.iter().map(|p| p[0])).collect();
        let large = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((large - 2.0 * DISQUE).abs() < 2.0 * DISQUE / CASES_LUNE as f64 + 1e-6, "{large}");
    }

    #[test]
    fn la_nouvelle_lune_est_sombre_et_la_pleine_lune_claire_avec_ses_mers() {
        let c = CielDuJour::du_jeu();
        let compter = |jours: f64, heure: f32| {
            let mut q = Vec::new();
            let lune = c.lune(heure, jours);
            lune_en_cases(&mut q, [0.0; 3], lune, c.soleil(heure), 1.0);
            q
        };
        let claires = |q: &[WorldQuad]| q.iter().filter(|q| q.color >> 24 > 0x80).count();
        let pleine = compter(0.0, 0.0);
        let premier_quartier = compter(6.0, 18.0);
        let nouvelle = compter(4.0, 12.0);
        assert!(claires(&pleine) > 70, "{}", claires(&pleine));
        assert_eq!(claires(&nouvelle), 0);
        let pq = claires(&premier_quartier);
        assert!(pq > 20 && pq < claires(&pleine) - 20, "{pq}");
        // La carte des mers : toujours les mêmes cases sombres.
        let mers = pleine.iter().filter(|q| q.color & 0xFF_FFFF == 0xC0C0B8).count();
        let attendues = MERS.iter().map(|l| l.matches('m').count()).sum::<usize>();
        assert!(mers > 0 && mers <= attendues, "{mers} sur {attendues}");
    }
}
