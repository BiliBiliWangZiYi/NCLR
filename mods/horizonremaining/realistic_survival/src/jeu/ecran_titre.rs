//! L'écran titre du mod : le prototype validé par Kolann (`communication/ecran-titre/proto.html`)
//! dessiné à la place de la page principale du titre.
//!
//! - Fond : l'image clé, avec un zoom lent vers le personnage et le feu ; neige qui dérive, braises
//!   qui montent du feu.
//! - Logo empilé dans le ciel, menu Solo, Multijoueur, Mods, Options, Quitter ; l'entrée choisie est
//!   marquée par un petit thermomètre qui se remplit de braise, avec une ligne d'aide en givre.
//! - Les boutons font ce que font ceux du titre (`request_title`) ; la musique du menu devient la
//!   version acoustique.
//!
//! Images et musique : `outils/ecran_titre.py`. Les images forment l'atlas `realistic_survival:titre`
//! (`assets/realistic_survival/atlases/titre.json`) ; le fond y est coupé en tuiles de 240 × 216, car
//! un atlas d'interface n'est pas fait pour une image de 1920 × 1080. Leur nom dans l'atlas du jeu est
//! cherché une fois l'atlas assemblé, et ce qui est trouvé ou non s'écrit dans
//! `logs/realistic_survival-ecran-titre.txt` de l'instance (le mod se laisse observer).
//!
//! Tant que le fond n'a pas été dessiné une fois, la page du jeu reste en place et garde ses clics :
//! un pack de ressources cassé ne bloque pas le titre.
//! Le dessin ne lit que l'horloge des ticks : rien ici ne touche à l'état gardé (règle 5).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::{
    ClientHost, DrawContext, GuiDraw, Identifier, Music, NativeTitleResult, ScreenView, TextureAtlasRegistration, TitleRequest,
};

use super::serveur::journal;

/// L'identifiant de la page principale du titre (`ScreenView::id`).
const TITRE: &str = "title";
/// La musique du menu du jeu, et la nôtre (`assets/realistic_survival/sounds.json`).
pub(crate) const MUSIQUE_MENU: &str = "minecraft:music.menu";
pub(crate) const MUSIQUE_TITRE: &str = "realistic_survival:music.titre";

/// L'atlas des images de l'écran titre, et le dossier de ses images sous `textures/`.
const ATLAS: &str = "titre";
const DOSSIER: &str = "gui/titre";
/// Le fond est coupé en `TUILES_X` × `TUILES_Y` tuiles de `TUILE_W` × `TUILE_H` (`outils/ecran_titre.py`).
const TUILES_X: u32 = 8;
const TUILES_Y: u32 = 5;
const TUILE_W: f32 = 240.0;
const TUILE_H: f32 = 216.0;
/// Le journal de l'écran titre, dans le dossier où tourne le jeu (l'instance).
const RAPPORT: &str = "logs/realistic_survival-ecran-titre.txt";

// Couleurs de la charte.
const BRAISE: u32 = 0xE0_6A_2C;
const GIVRE: u32 = 0x8E_C1_DB;
const ARDOISE: u32 = 0x1C_26_30;
const PARCHEMIN: u32 = 0xF1_E7_D0;
const BLANC: u32 = 0xFF_FF_FF;

/// Les images tirées par `outils/ecran_titre.py` et leur taille en pixels (ce que le script affiche) ;
/// le fond, lui, est en tuiles (`fond`).
const FOND: (&str, f32, f32) = ("fond", 1920.0, 1080.0);

// Les animations posées sur le fond, en pixels du fond de 1920 × 1080 : les mêmes valeurs que dans
// `outils/ecran_titre.py`, qui tire leurs images.
/// La lueur du feu sur le personnage et la roche : x, y, largeur et hauteur d'une tuile, colonnes, rangées.
const LUEUR: (f32, f32, f32, f32, u32, u32) = (1230.0, 300.0, 230.0, 195.0, 3, 4);
/// Les flammes : x, y, largeur, hauteur ; elles s'étirent depuis leur pied.
const FLAMME: [f32; 4] = [1620.0, 630.0, 100.0, 160.0];
/// La rivière ; ses reflets sont tirés à mi-résolution, en EAU_IMAGES images qui bouclent.
const EAU: [f32; 4] = [600.0, 540.0, 500.0, 360.0];
const EAU_IMAGES: u32 = 8;
/// Les touffes d'herbe : x, y, largeur, hauteur, et leur pied (où elles plient), dans leur image.
/// Les touffes sont dessinées plus grandes que sur le fond, depuis leur pied, pour qu'on les voie bouger.
const HERBE_GRANDIE: f32 = 1.6;
const HERBES: [([f32; 4], [f32; 2]); 3] = [
    ([1085.0, 890.0, 85.0, 70.0], [42.0, 62.0]),
    ([1785.0, 695.0, 60.0, 50.0], [30.0, 44.0]),
    ([1110.0, 950.0, 55.0, 40.0], [28.0, 35.0]),
];
const LOGO: (&str, f32, f32) = ("logo", 960.0, 617.0);
const VERSION: (&str, f32, f32) = ("version", 701.0, 41.0);
const VERSION_EN: (&str, f32, f32) = ("version_en", 672.0, 35.0);

/// Une entrée du menu : son libellé, sa ligne d'aide et ce qu'elle demande au titre.
struct Entree {
    libelle: (&'static str, f32, f32),
    aide: (&'static str, f32, f32),
    demande: fn() -> TitleRequest,
}

const ENTREES: [Entree; 5] = [
    Entree { libelle: ("solo", 311.0, 86.0), aide: ("aide_solo", 755.0, 46.0), demande: || TitleRequest::WorldList },
    Entree {
        libelle: ("multijoueur", 807.0, 86.0),
        aide: ("aide_multijoueur", 752.0, 44.0),
        demande: || TitleRequest::ServerList,
    },
    Entree { libelle: ("mods", 333.0, 86.0), aide: ("aide_mods", 587.0, 47.0), demande: || TitleRequest::Mods },
    Entree { libelle: ("options", 502.0, 86.0), aide: ("aide_options", 605.0, 45.0), demande: || TitleRequest::Options },
    Entree { libelle: ("quitter", 331.0, 67.0), aide: ("aide_quitter", 249.0, 44.0), demande: || TitleRequest::Quit },
];

const ENTREES_EN: [Entree; 5] = [
    Entree { libelle: ("solo_en", 844.0, 86.0), aide: ("aide_solo_en", 621.0, 45.0), demande: || TitleRequest::WorldList },
    Entree {
        libelle: ("multijoueur_en", 786.0, 85.0),
        aide: ("aide_multijoueur_en", 551.0, 38.0),
        demande: || TitleRequest::ServerList,
    },
    Entree { libelle: ("mods", 333.0, 86.0), aide: ("aide_mods_en", 698.0, 47.0), demande: || TitleRequest::Mods },
    Entree { libelle: ("options", 502.0, 86.0), aide: ("aide_options_en", 613.0, 45.0), demande: || TitleRequest::Options },
    Entree { libelle: ("quitter_en", 189.0, 67.0), aide: ("aide_quitter_en", 296.0, 45.0), demande: || TitleRequest::Quit },
];
const QUITTER: usize = 4;

/// Vrai si la locale du jeu est francophone (`fra_FR`, `fra_CA`, `fra_CH` en ISO 639-3 renvoyé par
/// `language.code` dans Minecraft 26.3 / Horizon, ou `fr_*` en ISO 639-1) ; sinon anglais (F-B1).
fn est_francais_code(code: Option<&str>) -> bool {
    let Some(c) = code else { return false };
    let bas = c.trim().to_ascii_lowercase();
    if bas.is_empty() || bas == "language.code" {
        return false;
    }
    matches!(bas.as_str(), "fr" | "fra")
        || bas.starts_with("fr_")
        || bas.starts_with("fr-")
        || bas.starts_with("fra_")
        || bas.starts_with("fra-")
}

fn est_francais(host: &dyn ClientHost) -> bool {
    est_francais_code(host.translate("language.code").as_deref())
}

/// Ticks du client depuis le lancement (le titre compris) : l'horloge des animations.
static TICKS: AtomicU64 = AtomicU64::new(0);
/// Le fond a été dessiné : l'écran du mod est en place et prend la main sur le titre.
static PRET: AtomicBool = AtomicBool::new(false);
/// Le refus du fond n'est écrit qu'une fois dans le journal.
static FOND_ABSENT_SIGNALE: AtomicBool = AtomicBool::new(false);
/// La musique du mod a déjà été notée dans le rapport.
static MUSIQUE_SIGNALEE: AtomicBool = AtomicBool::new(false);
/// Le nom de chaque image dans l'atlas d'interface du jeu, trouvé quand l'atlas est assemblé.
static NOMS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// Les écrans déjà notés dans le rapport (chacun une fois).
static ECRANS_VUS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
/// La demande à faire au titre au prochain tick (le dessin et les clics n'ont pas l'hôte mutable) :
/// 0 pour aucune, sinon l'indice de l'entrée plus un.
static DEMANDE: AtomicU8 = AtomicU8::new(0);

/// Ce que l'écran retient d'une image à l'autre.
struct Etat {
    /// L'entrée choisie, et l'heure (en secondes) où elle l'a été : le mercure monte depuis.
    choisie: usize,
    depuis: f32,
    /// La dernière position de la souris : seul un mouvement change l'entrée choisie, pour ne pas
    /// défaire un choix fait au clavier.
    souris: [f32; 2],
    /// Les rectangles cliquables des entrées, tels que la dernière image les a placés.
    zones: [[f32; 4]; 5],
}

static ETAT: Mutex<Etat> = Mutex::new(Etat { choisie: 0, depuis: 0.0, souris: [-1.0, -1.0], zones: [[0.0; 4]; 5] });

fn etat() -> std::sync::MutexGuard<'static, Etat> {
    ETAT.lock().unwrap_or_else(|e| {
        ETAT.clear_poison();
        e.into_inner()
    })
}

/// L'horloge de l'animation : le temps réel depuis le premier dessin, pas les ticks du jeu
/// (sur le titre, l'écran ne bougeait pas : les ticks n'y faisaient pas avancer le temps).
static DEBUT: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
static HORLOGE_SIGNALEE: AtomicBool = AtomicBool::new(false);

fn secondes(_partial: f32) -> f32 {
    // Le reste sur une heure : un f32 garde sa précision et les boucles restent continues.
    let t = DEBUT.elapsed().as_secs_f64();
    if t > 10.0 && !HORLOGE_SIGNALEE.swap(true, Ordering::Relaxed) {
        rapport(&format!(
            "horloge : {} ticks du jeu reçus en {t:.0} s de titre (les clics passent par eux)",
            TICKS.load(Ordering::Relaxed)
        ));
    }
    (t % 3600.0) as f32
}

fn argb(rgb: u32, a: f32) -> u32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (rgb & 0xFF_FFFF)
}

/// Un nombre de 0 à 1 tiré de `n` et `k`, toujours le même (les flocons et les braises gardent leur place).
fn alea(n: u32, k: u32) -> f32 {
    let mut x = (n as u64) << 32 | k as u64;
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// Ajoute une ligne au rapport de l'écran titre, et au journal.
fn rapport(ligne: &str) {
    use std::io::Write;
    journal(&format!("écran titre : {ligne}"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(RAPPORT) {
        let _ = writeln!(f, "{ligne}");
    }
}

fn noms() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
    NOMS.lock().unwrap_or_else(|e| {
        NOMS.clear_poison();
        e.into_inner()
    })
}

/// Toutes les images de l'écran, par leur nom de fichier.
fn images() -> Vec<String> {
    let mut v: Vec<String> = [LOGO.0, VERSION.0, VERSION_EN.0].iter().map(|s| s.to_string()).collect();
    for e in ENTREES.iter().chain(ENTREES_EN.iter()) {
        for nom in [e.libelle.0, e.aide.0] {
            if !v.iter().any(|x| x == nom) {
                v.push(nom.to_string());
            }
        }
    }
    for r in 0..TUILES_Y {
        for c in 0..TUILES_X {
            v.push(format!("fond_{c}_{r}"));
        }
    }
    for r in 0..LUEUR.5 {
        for c in 0..LUEUR.4 {
            v.push(format!("lueur_{c}_{r}"));
        }
    }
    v.extend((0..EAU_IMAGES).map(|i| format!("eau_{i}")));
    v.push("flamme".into());
    for i in 0..HERBES.len() {
        v.push(format!("herbe_{i}"));
        v.push(format!("herbe_fond_{i}"));
    }
    v
}

/// Partie `src` (en pixels de l'image) de l'image `nom`, dessinée dans `dst`.
fn morceau(draw: &mut dyn DrawContext, nom: &str, src: [f32; 4], dst: [f32; 4], teinte: Option<u32>) -> bool {
    let Some(n) = noms().get(nom).cloned() else {
        return false;
    };
    draw.sprite(&n, src, dst, teinte)
}

fn image(draw: &mut dyn DrawContext, (nom, w, h): (&str, f32, f32), dst: [f32; 4], teinte: Option<u32>) -> bool {
    morceau(draw, nom, [0.0, 0.0, w, h], dst, teinte)
}

/// Le recadrage `[x, y, w, h]` du fond (en pixels de l'image de 1920 × 1080) dessiné dans `[0, 0, W, H]`,
/// tuile par tuile. False si une tuile manque.
fn fond(draw: &mut dyn DrawContext, [cx, cy, cw, ch]: [f32; 4], [w, h]: [f32; 2]) -> bool {
    let (sx, sy) = (w / cw, h / ch);
    let mut ok = true;
    for r in 0..TUILES_Y {
        for c in 0..TUILES_X {
            let (tx, ty) = (c as f32 * TUILE_W, r as f32 * TUILE_H);
            let x0 = cx.max(tx);
            let y0 = cy.max(ty);
            let x1 = (cx + cw).min(tx + TUILE_W);
            let y1 = (cy + ch).min(ty + TUILE_H);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            // Un demi-pixel de plus à l'écran : pas de jour entre deux tuiles.
            let dst = [(x0 - cx) * sx, (y0 - cy) * sy, (x1 - x0) * sx + 0.5, (y1 - y0) * sy + 0.5];
            ok &= morceau(draw, &format!("fond_{c}_{r}"), [x0 - tx, y0 - ty, x1 - x0, y1 - y0], dst, None);
        }
    }
    ok
}

/// Un bruit lisse de 0 à 1 qui varie `vitesse` fois par seconde : le vacillement d'une flamme.
fn bruit(t: f32, vitesse: f32, graine: u32) -> f32 {
    let x = t * vitesse;
    let i = x.floor();
    let f = x - i;
    let f = f * f * (3.0 - 2.0 * f);
    let a = alea(i as u32, graine);
    let b = alea(i as u32 + 1, graine);
    a + (b - a) * f
}

/// L'éclat du feu à l'instant `t`, de 0 à 1 : lent souffle, crépitement rapide et quelques sursauts.
fn eclat(t: f32) -> f32 {
    let souffle = 0.5 + 0.5 * (t * 1.7).sin() * (t * 0.63 + 1.0).sin();
    let crepite = bruit(t, 14.0, 91);
    let vif = bruit(t, 23.0, 93);
    let sursaut = bruit(t, 3.1, 92).powi(2);
    let e = 0.25 * souffle + 0.45 * crepite + 0.2 * vif + 0.4 * sursaut - 0.15;
    // Contraste poussé : le feu passe franchement du sombre au vif, ce qui fait vibrer sa lumière.
    let e = e.clamp(0.0, 1.0);
    e * e * (3.0 - 2.0 * e)
}

/// L'image `nom` (`taille` en pixels) posée à l'écran par une suite de transformations : déplacée,
/// tournée, étirée. `additif` l'ajoute à ce qui est dessous (une lumière) au lieu de la poser dessus.
fn peindre(draw: &mut dyn DrawContext, nom: &str, taille: [f32; 2], pose: Vec<PoseOp>, couleur: u32, additif: bool) {
    // L'image est lue directement (`blit`), pas dans un atlas : `blitSprite` ne cherche que dans l'atlas
    // des icônes du jeu, où les images du titre ne sont pas, et ne dessinait rien.
    // `taille` est la taille de l'image elle-même, en pixels.
    // Le mode additif ne montre rien dans le jeu : une lumière est une image transparente posée par-dessus,
    // et son intensité (le gris de `couleur`) devient son opacité.
    let [tw, th] = [taille[0] as i32, taille[1] as i32];
    let couleur = if additif { (couleur & 0xFF) << 24 | 0xFF_FFFF } else { couleur };
    let lot = [
        GuiDraw::Push(pose),
        GuiDraw::Blit {
            texture: format!("{}:{DOSSIER}/{nom}", crate::jeu::etat::MOD_ID).into(),
            blend: Blend::Textured,
            x: 0,
            y: 0,
            w: tw,
            h: th,
            uv: [0.0, 0.0],
            src: [tw, th],
            tex: [tw, th],
            color: couleur,
        },
        GuiDraw::Pop,
    ];
    if let Err(e) = draw.gui_paint(&lot) {
        if !PEINTURE_REFUSEE.swap(true, Ordering::Relaxed) {
            rapport(&format!("animation : le dessin de « {nom} » est refusé ({e:?})"));
        }
    }
}

static PEINTURE_REFUSEE: AtomicBool = AtomicBool::new(false);

/// Gris opaque d'intensité `v` (0 à 1) : la teinte d'une image ajoutée, qui en règle la force.
fn gris(v: f32) -> u32 {
    let g = (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | g << 16 | g << 8 | g
}

/// Ce qui bouge dans l'image clé : la rivière qui scintille, l'herbe qui plie au vent, les flammes et leur
/// lumière qui danse sur le personnage et la roche. `vers` met un point du fond (en pixels de 1920 × 1080) à
/// l'écran, `s` est la taille à l'écran d'un pixel du fond, `vent` la dérive de la neige.
fn animer(draw: &mut dyn DrawContext, t: f32, vers: &dyn Fn(f32, f32) -> [f32; 2], s: f32, vent: f32) {
    // La rivière : deux images de reflets voisines, fondues l'une dans l'autre.
    let pas = t * 3.0;
    let i = pas.floor() as u32 % EAU_IMAGES;
    let f = pas.fract();
    let [ex, ey] = vers(EAU[0], EAU[1]);
    let taille_eau = [EAU[2] / 2.0, EAU[3] / 2.0];
    for (n, poids) in [(i, 1.0 - f), ((i + 1) % EAU_IMAGES, f)] {
        let pose = vec![PoseOp::Translate(ex, ey), PoseOp::Scale(2.0 * s, 2.0 * s)];
        peindre(draw, &format!("eau_{n}"), taille_eau, pose, gris(poids * 0.9), true);
    }

    // L'herbe : le fond sans la touffe, puis la touffe qui ploie depuis son pied. Le vent de la neige la couche
    // un peu, et chaque brin frémit à son rythme.
    // Tous les fonds d'abord : deux touffes voisines se chevauchent, le fond de l'une ne doit pas couper l'autre.
    for (n, ([x, y, w, h], _)) in HERBES.iter().enumerate() {
        let [hx, hy] = vers(*x, *y);
        morceau(draw, &format!("herbe_fond_{n}"), [0.0, 0.0, *w, *h], [hx, hy, w * s, h * s], None);
    }
    for (n, ([x, y, w, h], [px, py])) in HERBES.iter().enumerate() {
        let k = n as f32 * 1.7;
        // Penché par le vent (jusqu'à 9°), balancé lentement (±5°) et secoué par les rafales (±3°).
        let ploie = (vent / 28.0).clamp(-0.4, 1.0) * 0.16 + 0.09 * (t * 1.6 + k).sin()
            + 0.055 * (t * 7.3 + k).sin() * bruit(t, 0.9, 40 + n as u32);
        let [bx, by] = vers(x + px, y + py);
        let pose = vec![
            PoseOp::Translate(bx, by),
            PoseOp::Rotate(ploie),
            PoseOp::Scale(s * HERBE_GRANDIE, s * HERBE_GRANDIE),
            PoseOp::Translate(-px, -py),
        ];
        peindre(draw, &format!("herbe_{n}"), [*w, *h], pose, 0xFFFF_FFFF, false);
    }

    // La lumière du feu sur le personnage et la roche : elle suit l'éclat des flammes.
    let e = eclat(t);
    let (lx, ly, tw, th, nc, nr) = LUEUR;
    for r in 0..nr {
        for c in 0..nc {
            let [x, y] = vers(lx + c as f32 * tw, ly + r as f32 * th);
            // Un demi-pixel de recouvrement serait doublé en mode additif : les tuiles se touchent juste.
            let pose = vec![PoseOp::Translate(x, y), PoseOp::Scale(s, s)];
            peindre(draw, &format!("lueur_{c}_{r}"), [tw, th], pose, gris(0.1 + 0.75 * e), true);
        }
    }

    // Les flammes : deux copies ajoutées, étirées depuis le pied et balancées par le vent, chacune à son rythme.
    let [fx, fy, fw, fh] = FLAMME;
    let [pied_x, pied_y] = vers(fx + fw / 2.0, fy + fh - 10.0);
    for (n, decalage) in [(0u32, 0.0f32), (1, 0.37)] {
        let e = eclat(t + decalage);
        let haut = 0.85 + 0.45 * bruit(t, 7.0 + n as f32 * 2.3, 60 + n);
        let large = 0.94 + 0.12 * bruit(t, 5.0, 70 + n);
        let penche = 0.04 * (vent / 28.0) + 0.05 * (bruit(t, 2.5, 80 + n) - 0.5);
        let pose = vec![
            PoseOp::Translate(pied_x, pied_y),
            PoseOp::Rotate(penche),
            PoseOp::Scale(s * large, s * haut),
            PoseOp::Translate(-fw / 2.0, -(fh - 10.0)),
        ];
        peindre(draw, "flamme", [fw, fh], pose, gris((0.3 + 0.5 * e) * if n == 0 { 1.0 } else { 0.6 }), true);
    }
}

// ------------------------------------------------------------------ atlas

fn id(texte: &str) -> Option<Identifier> {
    Identifier::parse(texte).ok()
}

/// Déclare l'atlas des images de l'écran titre (`register_texture_atlases`).
pub fn declarer_atlas(atlases: &mut Vec<TextureAtlasRegistration>) {
    let Some(a) = id(&format!("{}:{ATLAS}", crate::jeu::etat::MOD_ID)) else {
        return;
    };
    atlases.push(TextureAtlasRegistration { atlas: a.clone(), definition: a });
}

/// L'atlas d'interface est assemblé : on cherche le nom de chaque image, sous les formes que le jeu
/// peut lui donner, et on note dans le rapport ce qui est trouvé.
pub fn atlas_assemble(host: &dyn ClientHost) {
    let ns = crate::jeu::etat::MOD_ID;
    let mut trouves = HashMap::new();
    let mut manquants = Vec::new();
    let mut forme = String::new();
    for nom in images() {
        let candidats = [
            format!("{ns}:gui/atlases/{ATLAS}/{ns}/{DOSSIER}/{nom}"),
            format!("{ns}:gui/atlases/{ATLAS}/{ns}/{nom}"),
            format!("{ns}:{DOSSIER}/{nom}"),
            format!("{ns}:{nom}"),
        ];
        match candidats.iter().find(|c| id(c).is_some_and(|i| host.gui_sprite(&i).is_some())) {
            Some(c) => {
                if forme.is_empty() {
                    forme = c.clone();
                }
                trouves.insert(nom, c.clone());
            }
            None => manquants.push(nom),
        }
    }
    rapport(&format!(
        "atlas assemblé : {} images trouvées (par exemple {forme}), {} manquantes{}",
        trouves.len(),
        manquants.len(),
        if manquants.is_empty() { String::new() } else { format!(" : {}", manquants.join(", ")) }
    ));
    *noms() = trouves;
}

// ------------------------------------------------------------------ hooks

/// Chaque tick client, sur le titre aussi : l'horloge, et la demande d'un clic.
pub fn tick(host: &mut dyn ClientHost) {
    TICKS.fetch_add(1, Ordering::Relaxed);
    let d = DEMANDE.swap(0, Ordering::Relaxed);
    if d == 0 {
        return;
    }
    let i = (d - 1) as usize;
    let reponse = host.request_title((ENTREES[i].demande)());
    // Chaque choix va au rapport : c'est ce qui permet de vérifier les clics sans voir l'écran.
    if reponse == NativeTitleResult::Queued {
        rapport(&format!("clic : « {} » demandé au titre", ENTREES[i].libelle.0));
    } else {
        rapport(&format!("clic : « {} » refusé par le titre ({reponse:?})", ENTREES[i].libelle.0));
    }
}

/// Avant que le titre se dessine : on l'empêche de dessiner sa page quand la nôtre est prête.
pub fn avant(screen: &ScreenView<'_>) -> bool {
    screen.id == TITRE && PRET.load(Ordering::Relaxed)
}

/// Le jeu tourne hors écran (`--offscreen` : un essai piloté par le lanceur ou un agent).
pub(crate) fn hors_ecran() -> bool {
    static HORS_ECRAN: LazyLock<bool> = LazyLock::new(|| std::env::args().any(|a| a == "--offscreen"));
    *HORS_ECRAN
}

/// La musique du menu devient celle du mod ; hors écran, le menu se tait (demande de Kolann du
/// 16/12/2026 : pas de musique pendant les essais, qui tournent sans qu'on les regarde).
pub fn musique(music: &mut Option<Music>) {
    if music.as_ref().is_some_and(|m| m.sound == MUSIQUE_MENU) {
        if hors_ecran() {
            *music = None;
            if !MUSIQUE_SIGNALEE.swap(true, Ordering::Relaxed) {
                rapport("musique : muette, le jeu tourne hors écran");
            }
            return;
        }
        *music = Some(Music::new(MUSIQUE_TITRE, 20, 600, true));
        if !MUSIQUE_SIGNALEE.swap(true, Ordering::Relaxed) {
            rapport("musique : celle du menu est remplacée par celle du mod");
        }
    }
}

/// Un bouton de la souris sur le titre : true si l'écran du mod le prend (le titre ne le voit pas).
pub fn clic(screen: &ScreenView<'_>, bouton: i32) -> bool {
    if screen.id != TITRE || !PRET.load(Ordering::Relaxed) {
        return false;
    }
    if bouton == 0 {
        let [mx, my] = screen.mouse;
        let zones = etat().zones;
        if let Some(i) = zones.iter().position(|&[x, y, w, h]| mx >= x && mx < x + w && my >= y && my < y + h) {
            DEMANDE.store(i as u8 + 1, Ordering::Relaxed);
        }
    }
    // Tout clic est pris : les boutons du titre, qu'on ne voit plus, ne doivent pas répondre.
    true
}

/// Une touche sur le titre : flèches pour choisir, Entrée ou Espace pour valider. True si elle est prise.
pub fn touche(screen: &ScreenView<'_>, touche: &str) -> bool {
    if screen.id != TITRE || !PRET.load(Ordering::Relaxed) {
        return false;
    }
    let t = secondes(screen.partial_tick);
    let mut e = etat();
    let n = ENTREES.len();
    match touche {
        "key.keyboard.down" => {
            e.choisie = (e.choisie + 1) % n;
            e.depuis = t;
        }
        "key.keyboard.up" => {
            e.choisie = (e.choisie + n - 1) % n;
            e.depuis = t;
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" | "key.keyboard.space" => {
            DEMANDE.store(e.choisie as u8 + 1, Ordering::Relaxed);
        }
        // Tab mènerait le focus sur les boutons cachés du titre.
        "key.keyboard.tab" => {}
        _ => return false,
    }
    true
}

/// Après le titre : l'écran du mod, sur toute la fenêtre.
pub fn dessiner(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    {
        let mut vus = ECRANS_VUS.lock().unwrap_or_else(|e| e.into_inner());
        if !vus.contains(&screen.id) && vus.len() < 40 {
            vus.push(screen.id);
            drop(vus);
            rapport(&format!("écran vu : « {} »", screen.id));
        }
    }
    if screen.id != TITRE {
        return;
    }
    let [w, h] = draw.size();
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let t = secondes(screen.partial_tick);
    // Une unité : un pixel de la maquette de 1920 × 1080.
    let k = (w / 1920.0).min(h / 1080.0);

    // --- Fond, zoomé lentement (48 s dans un sens, 48 s dans l'autre) vers le personnage et le feu.
    let phase = (t / 48.0) % 2.0;
    let aller = if phase < 1.0 { phase } else { 2.0 - phase };
    let lisse = aller * aller * (3.0 - 2.0 * aller);
    let zoom = 1.02 + 0.10 * lisse;
    // Recadrage « cover » : la fenêtre peut ne pas être en 16:9.
    let (fw, fh) = (FOND.1, FOND.2);
    let (mut cw, mut ch) = (fw, fw * h / w);
    if ch > fh {
        ch = fh;
        cw = fh * w / h;
    }
    cw /= zoom;
    ch /= zoom;
    let (ox, oy) = (0.62, 0.58);
    let cx = ((fw - cw) * ox).clamp(0.0, fw - cw);
    let cy = ((fh - ch) * oy).clamp(0.0, fh - ch);
    if !fond(draw, [cx, cy, cw, ch], [w, h]) {
        PRET.store(false, Ordering::Relaxed);
        if !FOND_ABSENT_SIGNALE.swap(true, Ordering::Relaxed) {
            rapport("le fond manque dans l'atlas de l'interface : le titre du jeu reste en place");
        }
        return;
    }
    PRET.store(true, Ordering::Relaxed);
    // Un point de l'image clé (de 0 à 1) à l'écran.
    let vers_ecran = |u: f32, v: f32| [(u * fw - cx) / cw * w, (v * fh - cy) / ch * h];

    // --- Neige qui dérive.
    // Le vent : une dérive vers la droite, et des rafales lentes qui la font varier.
    let vent = (t / 5.2).sin() * 18.0 + 10.0;
    let rafale = (t / 5.2).cos() * -5.2 * 18.0;
    let px = |x: f32, y: f32| vers_ecran(x / fw, y / fh);
    animer(draw, t, &px, w / cw, vent);
    for i in 0..170u32 {
        let r = (0.8 + alea(i, 1) * 2.0) * k;
        let v = (18.0 + alea(i, 2) * 28.0) * k;
        let a = 0.35 + alea(i, 3) * 0.55;
        let y = (alea(i, 4) * (h + 20.0) + t * v) % (h + 20.0) - 10.0;
        let d = alea(i, 5) * std::f32::consts::TAU + t * 0.9;
        let x0 = alea(i, 6) * (w + 100.0) + (10.0 * t + rafale) * r / 2.0 + d.sin() * 12.0 * k;
        let x = x0.rem_euclid(w + 100.0) - 50.0;
        draw.fill([x - r, y - r, 2.0 * r, 2.0 * r], argb(0xF1_F6_F9, a));
    }
    // --- Braises qui montent du feu (vers 87 % de la largeur, 66 % de la hauteur de l'image).
    let [fx, fy] = vers_ecran(0.865, 0.66);
    let s = w / cw * fw / 1920.0; // pixels de l'image clé à l'écran : les braises suivent le zoom
    for i in 0..70u32 {
        let duree = 1.6 + alea(i, 11) * 1.8;
        let age = (t + alea(i, 12) * duree) % duree;
        let vie = 1.0 - age / duree;
        let bx = fx + (alea(i, 13) - 0.5) * 44.0 * s + ((alea(i, 14) - 0.6) * 24.0 + vent * 0.6) * age * s
            + ((age + duree) * 4.0).sin() * 6.0 * s;
        let by = fy + (alea(i, 15) - 0.5) * 12.0 * s - (36.0 + alea(i, 16) * 34.0) * age * s;
        let r = (1.0 + alea(i, 17) * 1.4) * (0.5 + 0.5 * vie) * s;
        let c = if vie > 0.6 { 0xFF_C2_7A } else { BRAISE };
        draw.fill([bx - r, by - r, 2.0 * r, 2.0 * r], argb(c, vie));
    }

    // --- Voiles : le bas, et le coin bas gauche sous le menu. Le ciel reste clair pour le logo.
    draw.fill_gradient([0.0, h * 0.76, w, h * 0.24], argb(ARDOISE, 0.0), argb(ARDOISE, 0.72));
    // Une colonne d'un pixel d'interface par pas, bord à bord : des bandes plus larges qui se chevauchent
    // doublent le voile sur leur recouvrement et dessinent des rayures (vu en jeu le 15/12).
    let large = (w * 0.55).ceil().max(1.0);
    let colonnes = large as usize;
    for c in 0..colonnes {
        let u = c as f32 / large;
        let a = 0.82 * (1.0 - u).powf(1.6);
        draw.fill_gradient([c as f32, h * 0.34, 1.0, h * 0.66], argb(ARDOISE, 0.0), argb(ARDOISE, a));
    }

    // --- Logo dans le ciel.
    let marge = w * 0.062;
    let lw = (w * 0.30).min(600.0 * k);
    let lh = lw * LOGO.2 / LOGO.1;
    let ly = h * 0.045;
    image(draw, LOGO, [marge, ly, lw, lh], None);

    // --- Menu.
    let francais = est_francais(host);
    let entrees = if francais { &ENTREES } else { &ENTREES_EN };
    let version = if francais { VERSION } else { VERSION_EN };
    let mut e = etat();
    let [mx, my] = screen.mouse;
    let mut y = h * 0.47;
    let echelle_libelle = 40.0 / 96.0 * k;
    let echelle_aide = 19.0 / 40.0 * k;
    let mut zones = [[0.0f32; 4]; 5];
    for (i, en) in entrees.iter().enumerate() {
        if i == QUITTER {
            y += 14.0 * k;
            draw.fill([marge, y, 330.0 * k, (1.0 * k).max(0.5)], argb(PARCHEMIN, 0.18));
            y += 16.0 * k;
        }
        let choisie = i == e.choisie;
        let lh = en.libelle.2 * echelle_libelle;
        let ah = en.aide.2 * echelle_aide;
        let haut = 10.0 * k + lh + if choisie { 6.0 * k + ah } else { 0.0 } + 10.0 * k;
        zones[i] = [marge, y, (360.0 * k).max(en.libelle.1 * echelle_libelle + 40.0 * k), haut];

        // Le thermomètre : un tube, un bulbe, et le mercure qui monte quand l'entrée est choisie.
        let tx = marge;
        let ty = y + 10.0 * k + (lh - 38.0 * k) / 2.0;
        draw.fill([tx + 3.0 * k, ty, 6.0 * k, 28.0 * k], argb(PARCHEMIN, 0.25));
        let bulbe = if choisie { argb(BRAISE, 1.0) } else { argb(PARCHEMIN, 0.25) };
        draw.fill([tx, ty + 26.0 * k, 12.0 * k, 12.0 * k], bulbe);
        if choisie {
            let p = ((t - e.depuis) / 0.35).clamp(0.0, 1.0);
            let p = 1.0 - (1.0 - p) * (1.0 - p);
            let m = 24.0 * k * p;
            draw.fill([tx + 4.5 * k, ty + 30.0 * k - m, 3.0 * k, m], argb(BRAISE, 1.0));
        }

        // Le libellé, décalé de 6 px quand il est choisi, et sa ligne d'aide.
        let decale = if choisie { 6.0 * k } else { 0.0 };
        let lx = marge + 34.0 * k + decale;
        let teinte = if choisie {
            argb(BLANC, 1.0)
        } else if i == QUITTER {
            argb(PARCHEMIN, 0.7)
        } else {
            argb(PARCHEMIN, 1.0)
        };
        image(draw, en.libelle, [lx, y + 10.0 * k, en.libelle.1 * echelle_libelle, lh], Some(teinte));
        if choisie {
            let ay = y + 10.0 * k + lh + 6.0 * k;
            image(draw, en.aide, [lx, ay, en.aide.1 * echelle_aide, ah], Some(argb(GIVRE, 1.0)));
        }
        y += haut + 5.0 * k;
    }
    // La souris choisit l'entrée qu'elle survole, seulement quand elle bouge.
    if [mx, my] != e.souris {
        e.souris = [mx, my];
        if let Some(i) = zones.iter().position(|&[x, y, w, h]| mx >= x && mx < x + w && my >= y && my < y + h)
            && i != e.choisie
        {
            e.choisie = i;
            e.depuis = t;
        }
    }
    e.zones = zones;
    drop(e);

    // --- Ligne de version, en bas à gauche.
    let vh = version.2 * 17.0 / 36.0 * k;
    let vw = version.1 * 17.0 / 36.0 * k;
    image(draw, version, [marge, h - h * 0.032 - vh, vw, vh], Some(argb(PARCHEMIN, 0.85)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_langue_du_titre_suit_fr_sinon_anglais() {
        assert!(est_francais_code(Some("fra_FR")));
        assert!(est_francais_code(Some("fra_CA")));
        assert!(est_francais_code(Some("fra_CH")));
        assert!(est_francais_code(Some("fr_fr")));
        assert!(est_francais_code(Some("fr_ca")));
        assert!(est_francais_code(Some("FR_BE")));
        assert!(est_francais_code(Some("fr")));
        assert!(est_francais_code(Some("fra")));
        assert!(!est_francais_code(Some("eng_US")));
        assert!(!est_francais_code(Some("eng_GB")));
        assert!(!est_francais_code(Some("en_us")));
        assert!(!est_francais_code(Some("en_gb")));
        assert!(!est_francais_code(Some("deu_DE")));
        assert!(!est_francais_code(Some("de_de")));
        assert!(!est_francais_code(Some("bre_FR")));
        assert!(!est_francais_code(Some("vmf_DE")));
        assert!(!est_francais_code(Some("language.code")));
        assert!(!est_francais_code(None));
    }

    #[test]
    fn chaque_image_du_titre_existe_en_fr_et_en() {
        let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/realistic_survival/textures/gui/titre");
        for nom in images() {
            assert!(dossier.join(format!("{nom}.png")).is_file(), "image manquante : {nom}.png");
        }
    }
}
