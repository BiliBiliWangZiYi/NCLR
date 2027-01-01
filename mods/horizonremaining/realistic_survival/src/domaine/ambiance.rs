//! Ambiance des saisons (§7.4 et §7.5) : couleur de la lumière,
//! exposition, couleurs de végétation et couches sonores. Calculé côté client.

use super::meteo::{Ciel, MeteoJour};
use super::saisons::{Date, Famille, interpoler_annee};

/// Convertit une heure solaire (6 h au lever, 18 h au coucher ; `jour`) en `day_time` dans la journée (0 à 24 000).
pub fn heure_vers_ticks(heure: f32) -> i64 {
    (((heure - 6.0).rem_euclid(24.0)) * 1000.0) as i64
}

/// Convertit un `day_time` en heure solaire : 6 h au lever, 12 h à midi, 18 h au coucher, ceux du
/// jour des saisons quand il agit (`jour`), sinon ceux du jeu.
pub fn ticks_vers_heure(day_time: i64) -> f32 {
    (day_time.rem_euclid(24_000) as f32 / 1000.0 + 6.0).rem_euclid(24.0)
}

/// Couleur d'un corps noir, normalisée pour que 6 500 K donne du blanc (approximation de
/// Tanner Helland).
pub fn kelvin_rgb(kelvin: f32) -> [f32; 3] {
    fn brut(k: f32) -> [f32; 3] {
        let t = k / 100.0;
        let r = if t <= 66.0 {
            255.0
        } else {
            329.698_73 * (t - 60.0).powf(-0.133_204_76)
        };
        let g = if t <= 66.0 {
            99.470_8 * t.ln() - 161.119_57
        } else {
            288.122_16 * (t - 60.0).powf(-0.075_514_85)
        };
        let b = if t >= 66.0 {
            255.0
        } else if t <= 19.0 {
            0.0
        } else {
            138.517_73 * (t - 10.0).ln() - 305.044_8
        };
        [
            r.clamp(0.0, 255.0),
            g.clamp(0.0, 255.0),
            b.clamp(0.0, 255.0),
        ]
    }
    let c = brut(kelvin.clamp(1000.0, 40000.0));
    let blanc = brut(6500.0);
    let g = [c[0] / blanc[0], c[1] / blanc[1], c[2] / blanc[2]];
    // On garde la luminance : seule la teinte change.
    let moyenne = (g[0] + g[1] + g[2]) / 3.0;
    [g[0] / moyenne, g[1] / moyenne, g[2] / moyenne]
}

/// Réglage de l'image pour une saison et un moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Etalonnage {
    pub kelvin: f32,
    /// Exposition multiplicative (1 = neutre).
    pub exposition: f32,
    /// Saturation (1 = neutre).
    pub saturation: f32,
    /// Contraste (1 = neutre).
    pub contraste: f32,
}

impl Etalonnage {
    pub const NEUTRE: Etalonnage = Etalonnage {
        kelvin: 6500.0,
        exposition: 1.0,
        saturation: 1.0,
        contraste: 1.0,
    };

    fn melange(a: Etalonnage, b: Etalonnage, t: f32) -> Etalonnage {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Etalonnage {
            kelvin: l(a.kelvin, b.kelvin),
            exposition: l(a.exposition, b.exposition),
            saturation: l(a.saturation, b.saturation),
            contraste: l(a.contraste, b.contraste),
        }
    }

    /// Atténue l'effet : 0 rend le neutre, 1 l'effet entier.
    pub fn intensite(self, f: f32) -> Etalonnage {
        Etalonnage::melange(Etalonnage::NEUTRE, self, f.clamp(0.0, 1.0))
    }
}

/// Kelvins à l'aube et au crépuscule, en matinée et après-midi, à midi ; saturation et contraste
/// de midi ; exposition. Ordre : printemps, été, automne, hiver.
const TABLE: [([f32; 3], f32, f32, f32); 4] = [
    ([3800.0, 5800.0, 6200.0], 1.20, 1.00, 1.05),
    ([3400.0, 5500.0, 6000.0], 1.00, 1.10, 1.00),
    ([3000.0, 4800.0, 5400.0], 1.10, 1.00, 0.95),
    // Hiver pâle (Kolann, 15/12/2026) : moins saturé, contraste adouci, exposition neutre (il était assombri).
    ([4500.0, 7000.0, 7500.0], 0.80, 0.88, 1.00),
];

/// Étalonnage d'une saison (index 0 à 3) à une heure apparente.
fn etalonnage_saison(s: usize, heure: f32) -> Etalonnage {
    let (k, sat, con, expo) = TABLE[s];
    // Distance à midi en heures apparentes (le jour apparent dure 12 h, de 6 h à 18 h).
    let d = (heure - 12.0).abs();
    let kelvin = if d >= 6.0 {
        k[0]
    } else if d >= 3.0 {
        k[0] + (k[1] - k[0]) * (6.0 - d) / 3.0
    } else {
        k[1] + (k[2] - k[1]) * (3.0 - d) / 3.0
    };
    let midi = (1.0 - d / 6.0).clamp(0.0, 1.0);
    Etalonnage {
        kelvin,
        exposition: expo,
        saturation: 1.0 + (sat - 1.0) * midi,
        contraste: 1.0 + (con - 1.0) * midi,
    }
}

/// Étalonnage d'une date, d'une heure apparente et d'une météo, avant l'intensité réglée.
pub fn etalonnage(
    date: &Date,
    heure_apparente: f32,
    meteo: &MeteoJour,
    famille: Famille,
) -> Etalonnage {
    if matches!(famille, Famille::Nether | Famille::End) {
        return Etalonnage::NEUTRE;
    }
    // Mélange des quatre saisons, comme les températures : jamais de saut.
    let poids = |i: usize| {
        let mut c = [0.0; 4];
        c[i] = 1.0;
        interpoler_annee(date.position, c)
    };
    let mut e = Etalonnage {
        kelvin: 0.0,
        exposition: 0.0,
        saturation: 0.0,
        contraste: 0.0,
    };
    for s in 0..4 {
        let w = poids(s);
        let x = etalonnage_saison(s, heure_apparente);
        e.kelvin += x.kelvin * w;
        e.exposition += x.exposition * w;
        e.saturation += x.saturation * w;
        e.contraste += x.contraste * w;
    }
    match meteo.ciel {
        Ciel::Depression => {
            e.kelvin += 800.0;
            e.saturation *= 0.8;
            // Plus sombre à mesure que l'hiver s'installe : sans saut.
            e.exposition -= 0.10 * poids(3);
        }
        Ciel::Brouillard => e.contraste *= 0.85,
        Ciel::Orage => {
            e.kelvin += 800.0;
            e.saturation *= 0.8;
            e.exposition *= 0.75;
        }
        Ciel::Anticyclone => {}
    }
    if famille.chaleur_tropicale() {
        e = Etalonnage::melange(Etalonnage::NEUTRE, e, 0.5);
    }
    e
}

/// La neige au sol renvoie la lumière (§7.4 c, lot « sol ») : +0,10 d'exposition quand elle couvre
/// tout le sol autour du joueur, en proportion de la part couverte (0 à 100 %). Le serveur compte la
/// part (`jeu::sol`) ; le client ne fait que l'appliquer. Rien dans le Nether ni dans l'End.
pub const REVERBERATION_NEIGE: f32 = 0.10;

pub fn reverberation(mut e: Etalonnage, part_couverte: u8, famille: Famille) -> Etalonnage {
    if matches!(famille, Famille::Nether | Famille::End) {
        return e;
    }
    e.exposition += REVERBERATION_NEIGE * part_couverte.min(100) as f32 / 100.0;
    e
}

/// Les huit `vec4` passés au pack de shaders du mod (`frame.mods`).
/// 0 : gains RVB et exposition ; 1 : saturation, contraste, intensité, saison (0 à 1).
pub fn parametres_shader(e: &Etalonnage, position_annee: f32) -> [[f32; 4]; 8] {
    let g = kelvin_rgb(e.kelvin);
    let mut p = [[0.0; 4]; 8];
    p[0] = [g[0], g[1], g[2], e.exposition];
    p[1] = [e.saturation, e.contraste, 1.0, position_annee];
    p
}

/// Multiplie une couleur de brouillard ou de ciel par la teinte et l'exposition.
pub fn teinter(rgb: [f32; 3], e: &Etalonnage) -> [f32; 3] {
    let g = kelvin_rgb(e.kelvin);
    [
        (rgb[0] * g[0] * e.exposition).clamp(0.0, 1.0),
        (rgb[1] * g[1] * e.exposition).clamp(0.0, 1.0),
        (rgb[2] * g[2] * e.exposition).clamp(0.0, 1.0),
    ]
}

/// Roux de l'automne et gris-vert de l'hiver.
const ROUX: u32 = 0x00C0_6A2A;
/// Hiver plus froid et moins saturé (Kolann, 15/12/2026) : un gris-vert bleuté.
const GRIS_VERT: u32 = 0x006E_8488;
/// L'herbe d'hiver des familles tempérées : paille, jaune-gris, dans la palette des feuilles sèches
/// des feuillus (revue E4 du lot des feuillus).
const PAILLE: u32 = 0x00A8_9C6C;

/// Couleur cible de la végétation et part du mélange vers elle : roux en automne, gris-vert en hiver
/// (paille dans la famille tempérée, revue E4). L'herbe partout, et le feuillage hors des feuillus
/// caducs (`feuillus_ici`).
pub fn vegetation(date: &Date, famille: Famille) -> (u32, f32) {
    let roux = interpoler_annee(date.position, [0.0, 0.0, 0.55, 0.0]);
    let gris = interpoler_annee(date.position, [0.0, 0.0, 0.0, 0.5]);
    let somme = roux + gris;
    if somme.is_nan() || somme <= 0.0 {
        return (ROUX, 0.0);
    }
    let hiver = if famille == Famille::Temperee { PAILLE } else { GRIS_VERT };
    // Les deux teintes se mêlent au prorata : pas de bascule quand les courbes se croisent.
    (melanger_couleur(ROUX, hiver, gris / somme), somme.min(1.0))
}

/// Une essence de feuillu caduc, pour sa couleur d'automne et son calendrier (revue E3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Essence {
    /// Chêne, chêne noir, lianes : le feuillage du biome. Automne roux.
    Chene,
    /// Bouleau : couleur fixe du jeu, teinte du mod. Automne doré, trois jours plus tôt.
    Bouleau,
}

impl Essence {
    /// Avance du calendrier de l'essence, en part d'année : trois jours de 28 par saison pour le
    /// bouleau, qui jaunit et perd ses feuilles avant le chêne.
    fn avance(self) -> f32 {
        match self {
            Essence::Chene => 0.0,
            Essence::Bouleau => 3.0 / 112.0,
        }
    }

    /// Couleurs du cœur et de la fin de l'automne.
    fn automne(self) -> (u32, u32) {
        match self {
            Essence::Chene => (ORANGE_ROUX, BRUN_ROUX),
            Essence::Bouleau => (DORE, BRUN_DORE),
        }
    }

    /// Part du mélange vers la couleur de la saison. Le vert du bouleau du jeu (`0x80A755`) gardé à
    /// 20 % tirait l'or vers un moutarde olive : le bouleau prend la couleur de la saison plus
    /// franchement, jusqu'à 95 % (Kolann, 16/12/2026 : « plus doré et clair »).
    fn part(self, part: f32) -> f32 {
        match self {
            Essence::Chene => part,
            Essence::Bouleau => (part * PART_BOULEAU).min(PART_BOULEAU_MAX),
        }
    }
}

const PART_BOULEAU: f32 = 0.95 / 0.8;
const PART_BOULEAU_MAX: f32 = 0.95;

/// Repères du feuillage caduc (décisions de Kolann du 16/12/2026 : automne roux, hiver brun-gris ;
/// revues E1 à E3 et F4) : position dans l'année (0 au début du printemps), couleur visée et part du
/// mélange vers elle. Vert tout l'été ; le jaunissement commence au premier jour de l'automne (0,50) :
/// vert-jaune, puis la couleur d'automne de l'essence en son cœur, brune à sa fin ; feuilles sèches
/// brun-gris, restées sur l'arbre, au cœur de l'hiver ; reverdi avant le cœur du printemps. Entre
/// deux repères, couleur et part glissent en ligne droite. `COEUR` et `FIN` : la couleur de
/// l'essence. Les parts sont réglées pour être vues telles quelles : l'intensité de l'ambiance ne
/// les dilue pas (revue E1).
const COEUR: u32 = 1;
const FIN: u32 = 2;
const FEUILLAGE_CADUC: [(f32, u32, f32); 8] = [
    (0.10, BRUN_GRIS, 0.0),
    (0.50, VERT_JAUNE, 0.0),
    (0.56, VERT_JAUNE, 0.45),
    (0.625, COEUR, 0.8),
    (0.72, FIN, 0.8),
    (0.80, BRUN_GRIS, 0.8),
    (0.875, BRUN_GRIS, 0.85),
    (1.0, BRUN_GRIS, 0.55),
];
const VERT_JAUNE: u32 = 0x00A8_AC3A;
const ORANGE_ROUX: u32 = 0x00E4_5E1A;
const BRUN_ROUX: u32 = 0x00A4_4A22;
/// L'or du bouleau (revue E3). La texture des feuilles du jeu, grise, multiplie la teinte et
/// l'assombrit : pour qu'un bouleau paraisse `D8B030` à l'écran, la teinte prend ce doré à pleine
/// lumière (même rapport rouge sur vert, 1,23), `FFD039` (Kolann, 16/12/2026 : « plus doré et
/// clair »).
const DORE: u32 = 0x00FF_D039;
const BRUN_DORE: u32 = 0x00A8_7A34;
/// Feuilles sèches restées sur l'arbre (revue E2) : un brun-gris clair, qui ne retombe pas dans le
/// vert sous la lumière froide du matin d'hiver. Visé à l'écran : `9A8470` ; la texture des feuilles
/// assombrissant la teinte, celle-ci en prend une fois et demie la lumière, `E7C6A8` (16/12/2026 :
/// les cimes d'hiver paraissaient olive-gris foncé).
const BRUN_GRIS: u32 = 0x00E7_C6A8;

/// Couleur visée et part du mélange pour le feuillage d'une essence de feuillu caduc
/// (`FEUILLAGE_CADUC`). Une position non finie compte pour 0.
pub fn feuillage_caduc(date: &Date, essence: Essence) -> (u32, f32) {
    let p = if date.position.is_finite() { date.position } else { 0.0 };
    let x = (p + essence.avance()).rem_euclid(1.0);
    let n = FEUILLAGE_CADUC.len();
    let (coeur, fin) = essence.automne();
    let couleur = |c: u32| match c {
        COEUR => coeur,
        FIN => fin,
        c => c,
    };
    // Le repère d'avant et celui d'après, l'année bouclant de 1,0 sur 0,10.
    let i = FEUILLAGE_CADUC.iter().rposition(|r| r.0 <= x).unwrap_or(n - 1);
    let (a, b) = (FEUILLAGE_CADUC[i], FEUILLAGE_CADUC[(i + 1) % n]);
    let fin_ = if b.0 > a.0 { b.0 } else { b.0 + 1.0 };
    let x = if x < a.0 { x + 1.0 } else { x };
    let t = ((x - a.0) / (fin_ - a.0)).clamp(0.0, 1.0);
    (melanger_couleur(couleur(a.1), couleur(b.1), t), essence.part(a.2 + (b.2 - a.2) * t))
}

/// La teinte d'un feuillu caduc (revue F2 : une seule fonction, pour le chêne et le bouleau) :
/// `base` (0xRRGGBB, celle du biome ou la couleur fixe du bouleau), avivée au printemps sauf dans un
/// biome enneigé (`enneige`), puis mêlée vers la couleur de la saison (`feuillage_caduc`). `force` :
/// 1 pour la règle entière, 0 ou une valeur invalide pour la couleur `base` telle quelle ; ni
/// désaturation ni éclat d'hiver (revue E1).
pub fn teinte_feuillus(base: u32, essence: Essence, date: &Date, force: f32, enneige: bool) -> u32 {
    let base = base & 0xFF_FFFF;
    if force.is_nan() || force <= 0.0 {
        return base;
    }
    let force = force.min(1.0);
    // Une position non finie compte pour 0, pour l'éclat comme pour la couleur.
    let mut date = *date;
    if !date.position.is_finite() {
        date.position = 0.0;
    }
    let date = &date;
    let printemps = if enneige { 0.0 } else { printemps(date) * force };
    let (sat, eclat) = reglage_vegetation(printemps, 0.0);
    let avivee = saturer(base, sat, eclat) & 0xFF_FFFF;
    let (cible, part) = feuillage_caduc(date, essence);
    melanger_couleur(avivee, cible, part * force)
}

/// Éclat du printemps, demandé par Kolann le 15/12/2026 (« ajoute de la saturation et du glow au
/// printemps ») : part de 0 à 1, au plus fort au cœur du printemps, nulle de l'été à l'hiver.
pub fn printemps(date: &Date) -> f32 {
    interpoler_annee(date.position, [1.0, 0.0, 0.0, 0.0])
}

/// Part de l'hiver, de 0 à 1, au plus fort au cœur de l'hiver.
pub fn hiver(date: &Date) -> f32 {
    interpoler_annee(date.position, [0.0, 0.0, 0.0, 1.0])
}

/// Saturation gagnée au cœur du printemps (+45 %), éclat (+12 % de lumière) et saturation perdue
/// au cœur de l'hiver (-25 %, avant le mélange vers le gris-vert froid).
const SATURATION_PRINTEMPS: f32 = 0.45;
const ECLAT_PRINTEMPS: f32 = 0.12;
const DESATURATION_HIVER: f32 = 0.25;
/// Lumière gagnée par la végétation au cœur de l'hiver (+10 %) : un hiver pâle.
const ECLAT_HIVER: f32 = 0.10;

/// Saturation et éclat de la végétation pour une part de printemps et une part d'hiver (0 à 1
/// chacune, déjà multipliées par l'intensité réglée). NaN compte pour 0.
pub fn reglage_vegetation(printemps: f32, hiver: f32) -> (f32, f32) {
    let p = if printemps > 0.0 { printemps.min(1.0) } else { 0.0 };
    let h = if hiver > 0.0 { hiver.min(1.0) } else { 0.0 };
    (
        1.0 + SATURATION_PRINTEMPS * p - DESATURATION_HIVER * h,
        1.0 + ECLAT_PRINTEMPS * p + ECLAT_HIVER * h,
    )
}

/// Blanc bleuté de la brume d'hiver.
const BRUME: [f32; 3] = [0.86, 0.89, 0.93];
/// Part de la couleur du brouillard prise par la brume au cœur de l'hiver.
const PALEUR_BRUME: f32 = 0.45;
/// Au cœur de l'hiver, le brouillard commence à 45 % de la distance de vue au lieu d'aux
/// derniers blocs ; sa fin ne bouge pas : on voit aussi loin, le lointain s'estompe.
const BRUME_DEBUT: f32 = 0.45;

/// Au cœur de l'hiver, le voile de l'air (brouillard environnemental, de 0 à 1 024 blocs par beau
/// temps, mesuré le 15/12/2026) s'épaissit : sa fin se rapproche de 30 %.
const VOILE_HIVER: f32 = 0.30;

/// Fin du brouillard de l'air avec la brume : un voile léger sur toute la vue, qui ne touche pas
/// la distance de vue. Toujours après le début ; une valeur invalide est rendue telle quelle.
pub fn fin_voile(debut: f32, fin: f32, part: f32) -> f32 {
    if part.is_nan() || part <= 0.0 || !debut.is_finite() || !fin.is_finite() || fin <= debut {
        return fin;
    }
    (fin * (1.0 - VOILE_HIVER * part.min(1.0))).max(debut + 1.0)
}

/// Pâlit une couleur de brouillard vers le blanc bleuté de la brume (`part` de 0 à 1), d'autant
/// moins qu'elle est sombre : la nuit et l'orage restent sombres (revue F2).
pub fn palir(rgb: [f32; 3], part: f32) -> [f32; 3] {
    let lumiere = ((rgb[0] + rgb[1] + rgb[2]) / 3.0).clamp(0.0, 1.0);
    let t = if part > 0.0 { part.min(1.0) * PALEUR_BRUME * lumiere } else { 0.0 };
    [0, 1, 2].map(|i| (rgb[i] + (BRUME[i] - rgb[i]) * t).clamp(0.0, 1.0))
}

/// Rapproche la brume affichée de la brume voulue, d'un vingtième de l'écart par image : entrer
/// dans une grotte ou un désert l'efface en une seconde environ, sans saut (revue F4). Une voulue
/// invalide compte pour 0 (contre-revue passe 5, P4-m4).
pub fn approcher(affichee: f32, voulue: f32) -> f32 {
    let voulue = if voulue.is_finite() { voulue } else { 0.0 };
    if !affichee.is_finite() {
        return voulue;
    }
    let pas = (voulue - affichee) * 0.05;
    if pas.abs() < 0.001 { voulue } else { affichee + pas }
}

/// Début du brouillard de distance avec la brume (`part` de 0 à 1) : jamais plus loin qu'avant,
/// jamais au-delà de la fin, qui reste la distance de vue. Une valeur invalide est rendue telle quelle.
pub fn debut_brume(debut: f32, fin: f32, part: f32) -> f32 {
    if part.is_nan() || part <= 0.0 || !debut.is_finite() || !fin.is_finite() || fin <= 0.0 {
        return debut;
    }
    let voulu = fin * (1.0 - BRUME_DEBUT * part.min(1.0));
    debut.min(voulu).max(0.0)
}

/// Biome couvert de neige, qui ne prend pas l'éclat du printemps (revue ergonomie) : le nom après
/// l'espace de noms, comparé en entier (`mangrove_swamp` n'est pas `grove`).
pub fn biome_enneige(id: &str) -> bool {
    let nom = id.rsplit(':').next().unwrap_or(id);
    nom.starts_with("snowy")
        || nom.starts_with("frozen")
        || nom.starts_with("ice_")
        || matches!(nom, "grove" | "jagged_peaks")
}

/// Change la saturation (`sat`, 1 = rien) et la lumière (`eclat`, 1 = rien) d'une couleur RVB
/// 0xRRGGBB, en une passe : la teinte reste celle du biome. Une valeur invalide rend la couleur.
pub fn saturer(c: u32, sat: f32, eclat: f32) -> u32 {
    let c = c & 0xFF_FFFF;
    if !(sat.is_finite() && eclat.is_finite()) || (sat == 1.0 && eclat == 1.0) {
        return c;
    }
    let canaux = [((c >> 16) & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, (c & 0xFF) as f32];
    let gris = (canaux[0] + canaux[1] + canaux[2]) / 3.0;
    let v = canaux.map(|x| ((gris + (x - gris) * sat.max(0.0)) * eclat.max(0.0)).round().clamp(0.0, 255.0) as u32);
    (v[0] << 16) | (v[1] << 8) | v[2]
}

/// Mélange une couleur RVB 0xRRGGBB vers une autre.
pub fn melanger_couleur(de: u32, vers: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let canal = |c: u32, d: u32| -> u32 {
        let a = ((de >> d) & 0xFF) as f32;
        let b = ((c >> d) & 0xFF) as f32;
        ((a + (b - a) * t).round() as u32) << d
    };
    canal(vers, 16) | canal(vers, 8) | canal(vers, 0)
}

/// Une couche sonore à jouer en boucle, avec son volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Couche {
    pub son: String,
    pub volume: f32,
}

/// Où se trouve l'auditeur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ecoute {
    pub sous_terre: bool,
    pub abri: bool,
    pub y: f64,
    pub vent_kmh: f32,
    pub pluie: bool,
}

/// Couches sonores de la saison (§7.5). Les sons portent l'espace de noms du mod ; ils restent
/// muets tant qu'ils ne sont pas produits.
pub fn couches(date: &Date, heure: f32, famille: Famille, e: &Ecoute) -> Vec<Couche> {
    if e.sous_terre || matches!(famille, Famille::Nether | Famille::End) {
        return Vec::new();
    }
    let saison = ["printemps", "ete", "automne", "hiver"][date.saison.index()];
    let moment = if (5.0..8.0).contains(&heure) {
        "aube"
    } else if (8.0..19.0).contains(&heure) {
        "jour"
    } else {
        "nuit"
    };
    let exterieur = if e.abri { 0.3 } else { 1.0 };
    let faune = if e.y > 140.0 {
        0.0
    } else if e.pluie {
        0.3
    } else {
        1.0
    };
    let mut v = Vec::new();
    v.push(Couche {
        son: format!("realistic_survival:ambiance.{saison}.{moment}"),
        volume: 0.6 * exterieur * faune,
    });
    let vent = (e.vent_kmh / 60.0).clamp(0.0, 1.0) * if e.y > 140.0 { 1.3 } else { 1.0 };
    if vent > 0.05 {
        v.push(Couche {
            son: "realistic_survival:ambiance.vent".into(),
            volume: (vent * exterieur).min(1.0),
        });
    }
    if e.pluie {
        v.push(Couche {
            son: "realistic_survival:ambiance.pluie".into(),
            volume: 0.7 * exterieur,
        });
    }
    v.retain(|c| c.volume > 0.01);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::saisons::date;

    #[test]
    fn six_mille_cinq_cents_kelvins_sont_neutres() {
        let g = kelvin_rgb(6500.0);
        for c in g {
            assert!((c - 1.0).abs() < 1e-3);
        }
        let chaud = kelvin_rgb(3000.0);
        assert!(chaud[0] > chaud[2]);
        let froid = kelvin_rgb(9000.0);
        assert!(froid[2] > froid[0]);
    }

    #[test]
    fn la_conversion_des_ticks_fait_l_aller_retour() {
        for t in [0, 6000, 12000, 18000, 23999] {
            assert!((heure_vers_ticks(ticks_vers_heure(t)) - t).abs() <= 1);
        }
    }

    #[test]
    fn le_soir_d_automne_est_dore_et_le_midi_d_hiver_bleute() {
        let m = MeteoJour::default();
        let automne = etalonnage(&date(70, 0.0, 28), 18.5, &m, Famille::Temperee);
        assert!(automne.kelvin < 3500.0, "{}", automne.kelvin);
        let hiver = etalonnage(&date(98, 0.0, 28), 12.0, &m, Famille::Temperee);
        // Hiver pâle : bleuté, adouci, mais pas assombri par beau temps (Kolann, 15/12/2026).
        assert!(hiver.kelvin > 7000.0 && hiver.contraste < 0.95 && hiver.saturation < 0.9);
        assert!((hiver.exposition - 1.0).abs() < 0.01);
        assert_eq!(
            etalonnage(&date(98, 0.0, 28), 12.0, &m, Famille::Nether),
            Etalonnage::NEUTRE
        );
    }

    #[test]
    fn la_neige_au_sol_eclaire_l_image_selon_la_part_couverte() {
        let m = MeteoJour::default();
        let hiver = etalonnage(&date(98, 0.0, 28), 12.0, &m, Famille::Temperee);
        let couvert = reverberation(hiver, 100, Famille::Temperee);
        assert!((couvert.exposition - hiver.exposition - 0.10).abs() < 1e-6);
        let moitie = reverberation(hiver, 50, Famille::Temperee);
        assert!((moitie.exposition - hiver.exposition - 0.05).abs() < 1e-6);
        assert_eq!(reverberation(hiver, 0, Famille::Temperee), hiver);
        assert_eq!(reverberation(hiver, 250, Famille::Temperee), couvert, "une part hors bornes est ramenée");
        assert_eq!(reverberation(Etalonnage::NEUTRE, 100, Famille::Nether), Etalonnage::NEUTRE);
        // L'intensité réglée s'applique après : l'effet entier à 100 %, rien à 0 %.
        assert_eq!(couvert.intensite(0.0), Etalonnage::NEUTRE);
    }

    #[test]
    fn rien_ne_sonne_sous_terre() {
        let e = Ecoute {
            sous_terre: true,
            abri: false,
            y: 30.0,
            vent_kmh: 30.0,
            pluie: false,
        };
        assert!(couches(&date(0, 0.0, 28), 12.0, Famille::Temperee, &e).is_empty());
    }

    #[test]
    fn le_melange_de_couleur() {
        assert_eq!(melanger_couleur(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(melanger_couleur(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
    }

    #[test]
    fn la_depression_assombrit_sans_saut() {
        let depression = MeteoJour { ciel: Ciel::Depression, ..MeteoJour::default() };
        let jps = 28;
        let mut avant: Option<f32> = None;
        for pas in 0..=(4 * jps * 8) {
            let d = date(pas / 8, (pas % 8) as f32 / 8.0, jps as u32);
            let e = etalonnage(&d, 12.0, &depression, Famille::Temperee).exposition;
            if let Some(a) = avant {
                assert!((e - a).abs() < 0.01, "saut de {a} à {e} au pas {pas}");
            }
            avant = Some(e);
        }
        // Au cœur de l'hiver, une dépression assombrit encore de 0,10 (0,90 avec l'hiver pâle).
        let hiver = date(3 * jps + jps / 2, 0.0, jps as u32);
        assert!((etalonnage(&hiver, 12.0, &depression, Famille::Temperee).exposition - 0.90).abs() < 0.01);
    }

    #[test]
    fn le_printemps_avive_et_l_hiver_ternit_sans_changer_la_teinte() {
        let herbe = 0x91BD59;
        let ecart = |c: u32| ((c >> 8) & 0xFF) as i32 - (c & 0xFF) as i32;
        let (sat, eclat) = reglage_vegetation(1.0, 0.0);
        let vive = saturer(herbe, sat, eclat);
        assert!(ecart(vive) > ecart(herbe) && ((vive >> 8) & 0xFF) > 0xBD);
        let (sat, eclat) = reglage_vegetation(0.0, 1.0);
        let terne = saturer(herbe, sat, eclat);
        assert!(ecart(terne) < ecart(herbe) && ecart(terne) > 0);
        assert_eq!(reglage_vegetation(0.0, 0.0), (1.0, 1.0));
        assert_eq!(saturer(herbe, 1.0, 1.0), herbe);
        // Entre l'hiver et le printemps, une seule passe : pas d'écrêtage avant de ternir.
        let (sat, eclat) = reglage_vegetation(0.5, 0.5);
        assert!(sat > 1.0 && eclat > 1.0);
        // Un gris reste gris, le blanc ne déborde pas, l'octet haut est ignoré, NaN ne noircit pas.
        assert_eq!(saturer(0x808080, 1.45, 1.0), 0x808080);
        assert_eq!(saturer(0xFFFFFF, 1.45, 1.12), 0xFFFFFF);
        assert_eq!(saturer(0xFF00_0000 | herbe, 1.0, 1.0), herbe);
        assert_eq!(saturer(herbe, f32::NAN, 1.0), herbe);
        assert_eq!(reglage_vegetation(f32::NAN, f32::NAN), (1.0, 1.0));
        // L'hiver refroidit l'herbe : le bleu gagne sur le rouge après le mélange.
        let (cible, part) = vegetation(&date(98, 0.5, 28), Famille::Froide);
        let froide = melanger_couleur(terne, cible, part);
        let bleu_moins_rouge = |c: u32| (c & 0xFF) as i32 - ((c >> 16) & 0xFF) as i32;
        assert!(bleu_moins_rouge(froide) > bleu_moins_rouge(herbe));
    }

    #[test]
    fn la_brume_d_hiver_palit_sans_raccourcir_la_vue() {
        // Fin inchangée ailleurs : seul le début se rapproche.
        assert_eq!(debut_brume(180.0, 192.0, 0.0), 180.0);
        assert!((debut_brume(180.0, 192.0, 1.0) - 105.6).abs() < 0.01);
        assert_eq!(debut_brume(20.0, 192.0, 1.0), 20.0);
        assert_eq!(debut_brume(180.0, f32::INFINITY, 1.0), 180.0);
        assert_eq!(debut_brume(180.0, 192.0, f32::NAN), 180.0);
        let gris = palir([0.5, 0.6, 0.7], 1.0);
        assert!(gris[0] > 0.5 && gris[2] > 0.7 && gris[2] > gris[0]);
        assert_eq!(palir([0.5, 0.6, 0.7], 0.0), [0.5, 0.6, 0.7]);
        assert_eq!(palir([0.5, 0.6, 0.7], f32::NAN), [0.5, 0.6, 0.7]);
        assert!((fin_voile(0.0, 1024.0, 1.0) - 716.8).abs() < 0.01);
        assert_eq!(fin_voile(0.0, 1024.0, 0.0), 1024.0);
        assert_eq!(fin_voile(900.0, 1000.0, 1.0), 901.0);
        assert_eq!(fin_voile(0.0, f32::INFINITY, 1.0), f32::INFINITY);
        // La nuit reste sombre.
        let nuit = palir([0.02, 0.02, 0.04], 1.0);
        assert!(nuit[0] < 0.05 && nuit[2] < 0.07);
        // La brume affichée rejoint la voulue sans saut.
        let mut b = 1.0;
        for _ in 0..200 {
            let suivant = approcher(b, 0.0);
            assert!(b - suivant <= 0.051);
            b = suivant;
        }
        assert_eq!(b, 0.0);
        assert_eq!(approcher(f32::NAN, 0.3), 0.3);
        // Contre-revue passe 5, P4-m4 : une brume voulue invalide compte pour 0, jamais NaN.
        assert_eq!(approcher(f32::NAN, f32::NAN), 0.0);
        assert!(approcher(0.5, f32::NAN).is_finite());
        assert!(approcher(0.5, f32::INFINITY) < 0.5);
        // La végétation d'hiver est plus claire.
        assert!(reglage_vegetation(0.0, 1.0).1 > 1.0);
    }

    #[test]
    fn la_neige_ne_prend_pas_l_eclat_du_printemps() {
        assert!(biome_enneige("minecraft:snowy_plains"));
        assert!(biome_enneige("minecraft:grove"));
        assert!(biome_enneige("minecraft:ice_spikes"));
        assert!(!biome_enneige("minecraft:mangrove_swamp"));
        assert!(!biome_enneige("minecraft:plains"));
    }

    #[test]
    fn l_eclat_du_printemps_s_eteint_en_ete() {
        let jps = 28;
        let coeur_printemps = date(14, 0.5, jps);
        let coeur_ete = date(42, 0.5, jps);
        let hiver = date(98, 0.5, jps);
        assert!(printemps(&coeur_printemps) > 0.95);
        assert!(printemps(&coeur_ete) < 0.05);
        assert!(printemps(&hiver) < 0.05);
        assert!(super::hiver(&hiver) > 0.95);
        assert!(super::hiver(&coeur_ete) < 0.05);
    }

    #[test]
    fn la_vegetation_passe_du_roux_au_gris_sans_bascule() {
        let jps = 28u32;
        let canal = |c: u32, d: u32| ((c >> d) & 0xFF) as i32;
        let mut avant: Option<(u32, f32)> = None;
        for pas in (2 * jps as i64 * 8)..=(4 * jps as i64 * 8) {
            let d = date(pas / 8, (pas % 8) as f32 / 8.0, jps);
            let (c, part) = vegetation(&d, Famille::Froide);
            if let Some((ca, pa)) = avant {
                assert!((part - pa).abs() < 0.02, "part {pa} puis {part} au pas {pas}");
                for decalage in [16, 8, 0] {
                    assert!((canal(c, decalage) - canal(ca, decalage)).abs() <= 3, "{ca:06X} puis {c:06X} au pas {pas}");
                }
            }
            avant = Some((c, part));
        }
    }
    /// Décision de Kolann du 16/12/2026 : automne roux, hiver brun-gris, reverdi au printemps ; revues
    /// E2, E3 et F4 du lot des feuillus.
    #[test]
    fn le_feuillage_caduc_roussit_puis_brunit_puis_reverdit() {
        let a = |jour: i64| feuillage_caduc(&date(jour, 0.0, 28), Essence::Chene);
        let rouge_vert = |c: u32| ((c >> 16) & 0xFF) as i32 - ((c >> 8) & 0xFF) as i32;
        // Le cœur du printemps et tout l'été restent verts : le jaunissement part du jour 56 (F4).
        assert_eq!(a(14).1, 0.0);
        assert_eq!(a(42).1, 0.0);
        assert_eq!(a(55).1, 0.0, "dernier jour de l'été");
        assert_eq!(a(56).1, 0.0, "premier jour de l'automne, à l'aube du jaunissement");
        // Début d'automne vert-jaune, cœur orange-roux, fin brun-roux : de plus en plus roux.
        let (debut, coeur, fin) = (a(59), a(70), a(80));
        assert!(debut.1 > 0.0 && coeur.1 >= 0.75 && fin.1 >= 0.75, "{debut:?} {coeur:?} {fin:?}");
        assert!(rouge_vert(debut.0) < rouge_vert(coeur.0), "{debut:x?} {coeur:x?}");
        assert!(rouge_vert(coeur.0) > 60, "cœur de l'automne orange : {:06x}", coeur.0);
        // Cœur de l'hiver : feuilles sèches brun-gris clair (E2).
        assert_eq!(a(98), (BRUN_GRIS, 0.85));
        // Aucun saut d'un jour au suivant, fin d'année comprise, pour les deux essences.
        for essence in [Essence::Chene, Essence::Bouleau] {
            for j in 0..112 {
                let (c0, p0) = feuillage_caduc(&date(j, 0.0, 28), essence);
                let (c1, p1) = feuillage_caduc(&date(j + 1, 0.0, 28), essence);
                assert!((p1 - p0).abs() <= 0.15, "{essence:?} jour {j}");
                for d in [0, 8, 16] {
                    let e = ((c0 >> d) & 0xFF) as i32 - ((c1 >> d) & 0xFF) as i32;
                    assert!(e.abs() <= 30, "{essence:?} jour {j} : {c0:06x} -> {c1:06x}");
                }
            }
        }
    }

    /// Revue E3 : le bouleau est doré et en avance de trois jours sur le chêne roux.
    #[test]
    fn le_bouleau_est_dore_et_en_avance_sur_le_chene() {
        let chene = |j: i64| feuillage_caduc(&date(j, 0.0, 28), Essence::Chene);
        let bouleau = |j: i64| feuillage_caduc(&date(j, 0.0, 28), Essence::Bouleau);
        let vert = |c: u32| ((c >> 8) & 0xFF) as i32;
        // Au cœur de l'automne, l'or du bouleau garde plus de vert que le roux du chêne.
        let pres = |a: u32, b: u32| [0, 8, 16].iter().all(|d| (((a >> d) & 0xFF) as i32 - ((b >> d) & 0xFF) as i32).abs() <= 3);
        assert!(pres(bouleau(67).0, DORE), "{:06x}", bouleau(67).0);
        assert!(vert(bouleau(67).0) > vert(chene(70).0) + 40);
        // Trois jours d'avance : le bouleau du jour 67 est le chêne du jour 70, à la couleur près,
        // et il prend la couleur plus franchement (95 % au lieu de 80 %).
        assert!((bouleau(67).1 - 0.95).abs() < 1e-4 && (chene(70).1 - 0.8).abs() < 1e-4);
        // Doré franc à l'écran (texture grise) : le rouge passe le vert d'au moins 15 %, le bleu
        // reste bas, et la teinte est claire (16/12/2026 : « plus doré et clair »).
        let t = teinte_feuillus(0x80A755, Essence::Bouleau, &date(67, 0.0, 28), 1.0, false);
        let (r, v, b) = ((t >> 16) & 0xFF, (t >> 8) & 0xFF, t & 0xFF);
        assert!(r * 100 >= v * 115 && b < 80 && r >= 230, "{t:06x}");
        assert!(bouleau(57).1 > chene(57).1);
    }

    /// Revue F10 : saisons très courtes, bout d'année en fraction fine, position invalide.
    #[test]
    fn le_feuillage_caduc_tient_aux_saisons_courtes_et_aux_positions_limites() {
        for jps in [1u32, 2, 3] {
            for j in 0..(4 * jps as i64) {
                for essence in [Essence::Chene, Essence::Bouleau] {
                    let (_, part) = feuillage_caduc(&date(j, 0.0, jps), essence);
                    assert!((0.0..=0.95).contains(&part), "jps {jps} jour {j} : {part}");
                }
            }
            // Le cœur de l'été (deuxième saison) reste vert.
            assert_eq!(feuillage_caduc(&date(jps as i64 + jps as i64 / 2, 0.5, jps), Essence::Chene).1, 0.0);
        }
        // Un seul jour par saison : le printemps tombe à la position 0,0625, encore brun-gris.
        let (c, part) = feuillage_caduc(&date(0, 0.25, 1), Essence::Chene);
        assert_eq!(c, BRUN_GRIS);
        assert!((part - 0.55 * (1.0 - 0.0625 / 0.10)).abs() < 1e-3, "{part}");
        // De 0,999 à 0 : pas de saut.
        let mut fin = date(0, 0.0, 28);
        fin.position = 0.999;
        let mut debut = fin;
        debut.position = 0.0;
        let (a, b) = (feuillage_caduc(&fin, Essence::Chene), feuillage_caduc(&debut, Essence::Chene));
        assert!((a.1 - b.1).abs() < 0.01 && a.0 == b.0, "{a:?} {b:?}");
        // Une position NaN compte pour 0.
        let mut nan = debut;
        nan.position = f32::NAN;
        assert_eq!(feuillage_caduc(&nan, Essence::Chene), b);
        assert_eq!(teinte_feuillus(0x59AE30, Essence::Chene, &nan, 1.0, false), teinte_feuillus(0x59AE30, Essence::Chene, &debut, 1.0, false));
    }

    /// Revues E1 et F2 : une seule teinte, sans dilution ni désaturation ; 0 ou NaN : la base.
    #[test]
    fn la_teinte_des_feuillus_n_est_pas_diluee() {
        let base = 0x59AE30; // chêne de forêt
        let hiver = date(98, 0.0, 28);
        let t = teinte_feuillus(base, Essence::Chene, &hiver, 1.0, false);
        assert_eq!(t, melanger_couleur(base, BRUN_GRIS, 0.85));
        // Le rouge passe le vert : un brun, pas un kaki (E1).
        assert!(((t >> 16) & 0xFF) > ((t >> 8) & 0xFF), "{t:06x}");
        // Clair : la texture assombrit la teinte, qui doit garder assez de lumière pour paraître
        // `9A8470` à l'écran (16/12/2026), soit plus de 1,3 fois sa lumière.
        let lumiere = |c: u32| ((c >> 16) & 0xFF) + ((c >> 8) & 0xFF) + (c & 0xFF);
        assert!(lumiere(t) * 10 >= lumiere(0x9A8470) * 13, "{t:06x}");
        assert_eq!(teinte_feuillus(0xFF00_0000 | base, Essence::Chene, &hiver, 0.0, false), base);
        assert_eq!(teinte_feuillus(base, Essence::Chene, &hiver, f32::NAN, false), base);
        // Au printemps, l'éclat ne vient pas dans un biome enneigé.
        let printemps = date(14, 0.0, 28);
        assert_ne!(
            teinte_feuillus(base, Essence::Chene, &printemps, 1.0, false),
            teinte_feuillus(base, Essence::Chene, &printemps, 1.0, true)
        );
        assert_eq!(teinte_feuillus(base, Essence::Chene, &printemps, 1.0, true), base);
    }

    /// Revue E4 : l'herbe d'hiver tempérée tire vers la paille, pas vers le gris-vert bleuté.
    #[test]
    fn l_herbe_d_hiver_temperee_est_paille() {
        let d = date(98, 0.0, 28);
        let (tempere, _) = vegetation(&d, Famille::Temperee);
        let (froid, _) = vegetation(&d, Famille::Froide);
        let jaune = |c: u32| ((c >> 16) & 0xFF) as i32 + ((c >> 8) & 0xFF) as i32 - 2 * (c & 0xFF) as i32;
        assert!(jaune(tempere) > jaune(froid) + 60, "{tempere:06x} {froid:06x}");
        assert_eq!(vegetation(&date(42, 0.0, 28), Famille::Temperee).1, 0.0);
    }
}
