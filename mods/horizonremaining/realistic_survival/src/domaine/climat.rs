//! Température ambiante (§3) et ressentie (§4).

use super::jour::{self, CielDuJour};
use super::meteo::{MeteoJour, Precipitation, TempsIci, temps_ici};
use super::reglages::Reglages;
use super::saisons::{Date, Famille, coeurs_saison_regles, famille_du_biome, interpoler_annee};

/// Climat moyen d'un lieu : moyenne annuelle, écarts au cœur des quatre saisons, demi-écart du
/// jour et froid des nuits claires, ces trois derniers déjà multipliés par le coefficient du climat
/// (`Reglages::amplitudes_climat`, appliqué dans `du_biome` seulement). L'adaptateur le lisse sur les biomes voisins : une lisière (plaine et désert, forêt et
/// plage, taïga et forêt) ne fait jamais sauter la température d'un pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profil {
    pub moyenne: f32,
    pub saisons: [f32; 4],
    pub amplitude: f32,
    /// Ce que le rayonnement nocturne retire au plus, avant l'aube, par nuit claire à découvert
    /// (`RAYONNEMENT_NOCTURNE` aux normales).
    pub rayonnement: f32,
}

impl Profil {
    /// Profil d'un biome. `t_voisins` est la température vanilla moyennée autour du point : une
    /// rivière ou une plage prend la moyenne annuelle des terres qui la bordent.
    pub fn du_biome(
        biome: &str,
        t_vanilla: f32,
        humidite: f32,
        t_voisins: f32,
        r: &Reglages,
    ) -> Profil {
        let famille = famille_du_biome(biome, t_vanilla);
        let nom = biome.rsplit(':').next().unwrap_or(biome);
        let t = if famille == Famille::Ocean && !nom.ends_with("ocean") {
            t_voisins
        } else {
            t_vanilla
        };
        // Entre la taïga et la forêt, les saisons passent en douceur d'un climat à l'autre
        // (température vanilla de 0,2 à 0,4) au lieu de basculer au seuil de 0,3.
        let saisons = if matches!(famille, Famille::Froide | Famille::Temperee) {
            let part = ((t - 0.2) / 0.2).clamp(0.0, 1.0);
            let (f, m) = (
                coeurs_saison_regles(Famille::Froide, r.hiver_tempere_doux),
                coeurs_saison_regles(Famille::Temperee, r.hiver_tempere_doux),
            );
            std::array::from_fn(|i| f[i] + (m[i] - f[i]) * part)
        } else {
            coeurs_saison_regles(famille, r.hiver_tempere_doux)
        };
        // Le coefficient du climat (difficulté ou réglage) : la seule application. Les saisons
        // s'écartent autour de leur propre moyenne, pour que la moyenne de l'année ne bouge pas.
        let (k_saisons, k_jour) = r.amplitudes_climat();
        Profil {
            moyenne: temperature_biome(biome, famille, t, r),
            saisons: amplifier_saisons(saisons, k_saisons),
            amplitude: amplitude_jour_nuit(famille, humidite) * k_jour,
            rayonnement: RAYONNEMENT_NOCTURNE * k_jour,
        }
    }

    /// Moyenne pondérée de profils ; `None` sans aucun poids positif.
    pub fn lisser(echantillons: &[(Profil, f32)]) -> Option<Profil> {
        let total: f32 = echantillons.iter().map(|(_, p)| p.max(0.0)).sum();
        if total <= 0.0 {
            return None;
        }
        let mut m = Profil {
            moyenne: 0.0,
            saisons: [0.0; 4],
            amplitude: 0.0,
            rayonnement: 0.0,
        };
        for (p, poids) in echantillons {
            let w = poids.max(0.0) / total;
            m.moyenne += p.moyenne * w;
            m.amplitude += p.amplitude * w;
            m.rayonnement += p.rayonnement * w;
            for (s, v) in m.saisons.iter_mut().zip(p.saisons) {
                *s += v * w;
            }
        }
        Some(m)
    }
}

/// La précipitation vient d'un biome froid du jeu (température vanilla sous 0,15, celle où le jeu
/// fait neiger) : l'air qu'elle amène est déjà froid, elle le rafraîchit moins qu'une pluie
/// (`ambiante_surface` : -1 °C au lieu de -1,5). Ce terme ne sert qu'à ce calcul ; il ne dit pas s'il
/// neige ici : `neige_ici` le dit, d'après l'air du mod.
pub fn precipitation_de_biome_froid(precipitation: bool, t_vanilla: f32) -> bool {
    precipitation && t_vanilla < 0.15
}

/// Sous cette température de l'air (°C), la précipitation tombe en neige : jusqu'à +1 °C, comme une
/// neige de plaine tempérée (arbitrage C4 du lot « sol »).
pub const SEUIL_NEIGE: f32 = 1.0;

/// Neige-t-il ici ? La seule règle : une précipitation sur un air du mod (saison, météo, altitude et
/// pièce suivie comprises) sous `SEUIL_NEIGE`. Le sol des saisons, le HUD, la mouillure et
/// `/survie meteo` s'en servent ; le biome du jeu n'y entre pas.
pub fn neige_ici(precipitation: bool, t_air: f32) -> bool {
    precipitation && t_air.is_finite() && t_air < SEUIL_NEIGE
}

/// Le soleil donne-t-il sur ce point : de jour (`de_jour`), sous le ciel, sans précipitation. La seule
/// règle du soleil (séchage, vitrage, fonte de la neige).
pub fn soleil(ciel_visible: bool, heure: f32, precipitation: bool) -> bool {
    ciel_visible && de_jour(heure) && !precipitation
}

/// Ce que le climat doit savoir d'une position. Rempli par l'adaptateur `jeu::lecture`.
#[derive(Clone, Debug)]
pub struct Environnement {
    /// Identifiant du biome (pour les surcharges de la configuration).
    pub biome: String,
    /// Climat moyen du lieu, lissé sur les biomes voisins.
    pub profil: Profil,
    /// Température vanilla du biome, lissée sur les biomes voisins.
    pub t_vanilla: f32,
    /// Humidité vanilla (downfall), de 0 à 1.
    pub humidite: f32,
    /// La famille de climat du lieu (`famille_du_lieu`) : une rivière ou une plage a celle des terres
    /// voisines.
    pub famille: Famille,
    /// Altitude du point.
    pub y: f64,
    /// Heure solaire, 0 à 24 : 6 h au lever, 18 h au coucher (`ambiance::ticks_vers_heure` ; avec le
    /// jour des saisons, le lever et le coucher réels de la date, `domaine::jour`).
    pub heure: f32,
    /// Le ciel du jour (`domaine::jour`, figé du lever au lever) : hauteur du soleil et poids des
    /// heures en temps réel. Le jour du jeu dans les tests et sans le jour des saisons.
    pub ciel: CielDuJour,
    /// Le ciel est visible depuis le point.
    pub ciel_visible: bool,
    /// Sous terre : pas de ciel et plus de 6 blocs de terrain au-dessus.
    pub sous_terre: bool,
    /// De 0 (surface) à 1 (12 blocs de terrain au-dessus ou plus) : l'air passe peu à peu de celui
    /// du dehors à celui de la cave, sans saut à l'entrée d'une grotte (O7).
    pub profondeur: f32,
    /// Il pleut (ou neige) sur ce point.
    pub precipitation: bool,
    pub orage: bool,
    /// La précipitation vient d'un biome froid du jeu (`precipitation_de_biome_froid`) : elle
    /// rafraîchit moins l'air. Ne dit pas s'il neige (`neige_ici`).
    pub precipitation_froide: bool,
}

impl Environnement {
    /// Plaine tempérée à midi, utile aux tests.
    pub fn exemple() -> Environnement {
        Environnement::du_biome("minecraft:plains", 0.8, 0.4)
    }

    /// Un biome seul, sans voisins, à midi, climat aux normales réelles (×1,
    /// `Reglages::aux_normales`) : utile aux tests.
    pub fn du_biome(biome: &str, t_vanilla: f32, humidite: f32) -> Environnement {
        Environnement::du_biome_regle(biome, t_vanilla, humidite, &Reglages::aux_normales())
    }

    /// Le même, avec le coefficient du climat de `r`.
    pub fn du_biome_regle(biome: &str, t_vanilla: f32, humidite: f32, r: &Reglages) -> Environnement {
        Environnement {
            biome: biome.into(),
            profil: Profil::du_biome(biome, t_vanilla, humidite, t_vanilla, r),
            t_vanilla,
            humidite,
            famille: famille_du_biome(biome, t_vanilla),
            y: 64.0,
            heure: 12.0,
            ciel: CielDuJour::du_jeu(),
            ciel_visible: true,
            sous_terre: false,
            profondeur: 0.0,
            precipitation: false,
            orage: false,
            precipitation_froide: false,
        }
    }
}

/// Le jour, de 6 h à 18 h d'heure solaire : du lever au coucher réels quand le jour des saisons agit
/// (l'horloge du jeu avance alors à leur rythme, `domaine::jour`). Seule règle du jour et de la nuit.
pub fn de_jour(heure: f32) -> bool {
    (6.0..18.0).contains(&heure)
}

/// Moyenne annuelle selon la température vanilla, pour les climats tempérés et froids. Points
/// calés sur des normales réelles 1991-2020 : forêt (0,7) 11,5 °C comme un massif du centre de la
/// France, plaine (0,8) 12,5 °C comme le Bassin parisien, taïga (0,25) 4 °C comme la Finlande du
/// Sud, plaine enneigée (0) -2 °C, sommets gelés (-0,7) -12 °C.
/// Au-delà de 1, un biome de mod chaud mais classé tempéré continue de monter, jusqu'à 26 °C.
const MOYENNES_ANNUELLES: [(f32, f32); 8] = [
    (-0.7, -12.0),
    (0.0, -2.0),
    (0.25, 4.0),
    (0.5, 8.0),
    (0.7, 11.5),
    (0.8, 12.5),
    (1.0, 15.0),
    (2.0, 26.0),
];

/// Interpolation dans une table constante, x croissants et distincts (pas pour une table lue
/// dans la configuration). Une valeur non finie donne le premier point.
fn interpoler<const N: usize>(points: &[(f32, f32); N], x: f32) -> f32 {
    const { assert!(N >= 2) };
    debug_assert!(points.windows(2).all(|p| p[0].0 < p[1].0));
    let (premier, dernier) = (points[0], points[N - 1]);
    if !x.is_finite() {
        return premier.1;
    }
    if x <= premier.0 {
        return premier.1;
    }
    for paire in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (paire[0], paire[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    dernier.1
}

/// Moyenne annuelle d'un biome, en °C, sauf surcharge de la configuration. La saison et l'heure
/// s'y ajoutent dans `ambiante`.
pub fn temperature_biome(biome: &str, famille: Famille, t_vanilla: f32, r: &Reglages) -> f32 {
    if let Some(t) = r.biomes.get(biome) {
        return *t;
    }
    let nom = biome.rsplit(':').next().unwrap_or(biome);
    match famille {
        Famille::Nether => r.temperature_nether,
        Famille::End => r.temperature_end,
        // Forêt tropicale, savane, mangrove : 26 à 27 °C toute l'année (Manaus, Bamako).
        Famille::Tropicale | Famille::Savane => 26.0,
        // Désert chaud (In Salah, Ouargla : janvier 13, juillet 35) ; les badlands sont un plateau
        // plus frais. Relevé le 15/12/2026 par Kolann : « l'été dans le désert devrait être plus
        // chaud » (25 °C en fin d'été).
        Famille::Aride if nom.contains("badlands") => 17.0,
        Famille::Aride => 25.0,
        // La mer garde sa température : chaude, tiède, froide ou gelée selon le nom.
        Famille::Ocean if nom.contains("warm") && !nom.contains("lukewarm") => 25.0,
        Famille::Ocean if nom.contains("lukewarm") => 19.0,
        Famille::Ocean if nom.contains("frozen") => -3.0,
        Famille::Ocean if nom.contains("cold") => 7.0,
        Famille::Ocean if nom.ends_with("ocean") => 13.0,
        // Rivière, plage : la température des terres voisines (voir `Profil::du_biome`).
        _ => interpoler(&MOYENNES_ANNUELLES, t_vanilla),
    }
}

/// Les écarts des saisons `coeurs` multipliés par `k` autour de leur moyenne : la moyenne de l'année
/// (celle des quatre cœurs, `interpoler_annee` étant symétrique) ne bouge pas.
pub fn amplifier_saisons(coeurs: [f32; 4], k: f32) -> [f32; 4] {
    let m = coeurs.iter().sum::<f32>() / 4.0;
    coeurs.map(|s| m + (s - m) * k)
}

/// Ce que le rayonnement nocturne retire au plus par nuit claire, aux normales réelles (°C).
pub const RAYONNEMENT_NOCTURNE: f32 = 2.0;

/// Demi-écart entre le petit matin et l'après-midi, par ciel clair, selon l'humidité, aux normales
/// réelles (×1 ; le profil y applique le coefficient du climat) : désert et savane ±10 °C, plaine
/// ±6, forêt ±4,4, jungle ±4, mer ±2,5.
pub fn amplitude_jour_nuit(famille: Famille, humidite: f32) -> f32 {
    if famille == Famille::Ocean {
        return 2.5;
    }
    let h = if humidite.is_finite() {
        humidite.clamp(0.0, 1.0)
    } else {
        0.4
    };
    if h <= 0.4 {
        10.0 + (6.0 - 10.0) * (h / 0.4)
    } else {
        6.0 + (4.0 - 6.0) * ((h - 0.4) / 0.5).min(1.0)
    }
}

/// Écart à la moyenne du jour, de -1 (juste avant l'aube, 5 h) à +1 (14 h).
pub fn courbe_journee(heure: f32) -> f32 {
    let h = heure.rem_euclid(24.0);
    // Montée de 5 h à 14 h (9 h), descente de 14 h à 5 h (15 h).
    let (debut, duree, montee) = if (5.0..14.0).contains(&h) {
        (5.0, 9.0, true)
    } else {
        (14.0, 15.0, false)
    };
    let t = (h - debut).rem_euclid(24.0) / duree;
    let c = -(t * std::f32::consts::PI).cos();
    if montee { c } else { -c }
}

/// Bornes de l'air de surface (revue S5, F11) : un réglage extrême (moyenne d'un biome, coefficient
/// du climat, altitude) ne donne jamais un air hors de -70 à +60 °C. Choix de Claude du 16/12/2026, à
/// valider par Kolann.
pub const AIR_SURFACE_MIN: f32 = -70.0;
pub const AIR_SURFACE_MAX: f32 = 60.0;

/// Les vagues de chaleur et de froid ne comptent que pour moitié sous les tropiques (revue E14) :
/// l'air y varie peu d'un jour à l'autre. Choix de Claude du 16/12/2026, à valider par Kolann.
pub const PART_VAGUE_TROPIQUES: f32 = 0.5;

/// Température ambiante, celle du thermomètre.
pub fn ambiante(env: &Environnement, date: &Date, meteo: &MeteoJour, r: &Reglages) -> f32 {
    let base = env.profil.moyenne;
    if matches!(env.famille, Famille::Nether | Famille::End) {
        return base;
    }
    let p = if env.profondeur.is_finite() { env.profondeur.clamp(0.0, 1.0) } else { 0.0 };
    if p >= 1.0 {
        return temperature_cave(env.y, r);
    }
    // La seule borne de l'air de surface.
    let surface = ambiante_surface(env, date, meteo, r).clamp(AIR_SURFACE_MIN, AIR_SURFACE_MAX);
    surface + (temperature_cave(env.y, r) - surface) * p
}

/// Heure de l'aube des annonces (`aube`) : celle des tableaux du §7.2, au plus froid du jour.
pub const HEURE_AUBE: f32 = 5.0;

/// L'air attendu à l'aube (5 h) d'une date, au lieu de `env`, par ciel clair et sans précipitation,
/// avec la vague de `meteo` : « Cette nuit : jusqu'à -9 °C », « aubes vers -11 °C ici » (revue E5).
/// Dehors à découvert, même si le joueur est sous un toit ou sous terre. Une seule règle :
/// `ambiante`, à l'heure de l'aube.
pub fn aube(env: &Environnement, date: &Date, meteo: &MeteoJour, r: &Reglages) -> f32 {
    let mut e = env.clone();
    e.heure = HEURE_AUBE;
    e.ciel_visible = true;
    e.sous_terre = false;
    e.profondeur = 0.0;
    e.precipitation = false;
    e.orage = false;
    e.precipitation_froide = false;
    let clair = MeteoJour { ciel: super::meteo::Ciel::Anticyclone, ..*meteo };
    ambiante(&e, date, &clair, r)
}

/// L'air du dehors, sans la cave.
fn ambiante_surface(env: &Environnement, date: &Date, meteo: &MeteoJour, r: &Reglages) -> f32 {
    let base = env.profil.moyenne;
    // Saisons coupées : l'appelant passe une fin de printemps fixe (`saisons::date_effective`).
    let saison = interpoler_annee(date.position, env.profil.saisons);
    // Couvert et pluie ici (`temps_du_lieu`, la seule règle) : un ciel couvert divise l'écart du
    // jour par deux et retient le froid des nuits claires ; sous les tropiques, en proportion de la
    // force de l'averse (pas de saut à 18 h ni à 19 h).
    let t = temps_du_lieu(env, date, meteo, r);
    let amplitude = env.profil.amplitude * (1.0 - 0.5 * t.couvert);
    let clair = if env.ciel_visible { 1.0 - t.couvert } else { 0.0 };
    let horaire = ecart_horaire(env.heure, amplitude, env.profil.rayonnement, clair);
    // Les normales du §7.2 sont des moyennes de jours de 24 h vraies, longues nuits d'hiver
    // comprises : la courbe du jour, lue à l'heure solaire, ne doit pas les compter une deuxième
    // fois. On retire ce que la pondération par le temps réel ajoute à sa moyenne (D3).
    let (courbe, nuit) = ecarts_reels(&env.ciel);
    let compense = amplitude * courbe + env.profil.rayonnement * clair * nuit;
    let altitude = ecart_altitude(env.y, r);
    // Les nuages ont déjà réduit l'écart du jour : la pluie ne retire que l'air plus frais qu'elle
    // amène (un jour de pluie de printemps reste vers 8 à 12 °C l'après-midi) : -1,5 °C (-1 d'un
    // biome froid), -3 sous l'orage, en proportion de leur force.
    let pluie = if env.precipitation_froide { 1.0 } else { 1.5 };
    let mut temps = -(pluie * t.pluie + (3.0 - pluie) * t.orage);
    if r.modules.meteo {
        let part = if env.famille.chaleur_tropicale() { PART_VAGUE_TROPIQUES } else { 1.0 };
        temps += meteo.vague * part;
    }
    base + saison + horaire - compense + altitude + temps
}

/// L'heure d'horloge du lieu (`CielDuJour::heure_horloge_solaire`), celle que montre `/survie jour`
/// et que suivent les créneaux des tropiques (revue E1).
pub fn horloge(env: &Environnement) -> f32 {
    env.ciel.heure_horloge_solaire(env.heure)
}

/// Couvert et pluie ici, à l'heure de `env` (`meteo::temps_ici`, la seule règle) : l'air, la chaleur
/// des pièces (soleil, ciel, chaque heure de la moyenne du jour) et la neige du sol la lisent.
/// `env.precipitation` et `env.orage` sont la pluie du jeu sur le point, telle que l'adaptateur l'a
/// lue ; sous les tropiques, celle de l'heure de `env` est recalculée, si bien qu'un `env` dont on
/// change l'heure (moyenne D3) a la pluie de cette heure. Sous terre, rien ne tombe.
pub fn temps_du_lieu(env: &Environnement, date: &Date, meteo: &MeteoJour, r: &Reglages) -> TempsIci {
    let globale = Precipitation { pluie: env.precipitation, orage: env.orage };
    temps_ici(env.famille, date, horloge(env), globale, meteo.ciel, !env.sous_terre, r)
}

/// Une eau des terres : une rivière ou une plage (famille « océan » du jeu, sans être une mer). Son
/// climat, air et pluie, est celui des terres qui la bordent (`famille_du_lieu`, `profil_du_lieu`).
pub fn eau_des_terres(biome: &str, famille: Famille) -> bool {
    let nom = biome.rsplit(':').next().unwrap_or(biome);
    famille == Famille::Ocean && !nom.ends_with("ocean")
}

/// La famille des terres voisines : la plus lourde parmi `voisins` (famille et poids de chaque biome
/// du lissage), les eaux (mers, rivières, plages) mises à part. `None` sans terre autour. À poids
/// égal, la première lue l'emporte.
pub fn famille_des_terres(voisins: &[(Famille, f32)]) -> Option<Famille> {
    let mut poids: Vec<(Famille, f32)> = Vec::with_capacity(voisins.len());
    for &(f, p) in voisins {
        if f == Famille::Ocean || !p.is_finite() || p <= 0.0 {
            continue;
        }
        match poids.iter_mut().find(|(g, _)| *g == f) {
            Some((_, total)) => *total += p,
            None => poids.push((f, p)),
        }
    }
    let mut retenue: Option<(Famille, f32)> = None;
    for (f, p) in poids {
        if retenue.is_none_or(|(_, q)| p > q) {
            retenue = Some((f, p));
        }
    }
    retenue.map(|(f, _)| f)
}

/// La famille de climat d'un lieu : celle de son biome, sauf une rivière ou une plage, qui prend
/// celle des terres voisines (`famille_des_terres`) ; sans terre autour, la sienne. Une seule
/// règle pour la pluie, la neige, les vagues, l'ambiance et l'image : une rivière qui traverse un
/// village du désert est du désert (retour en jeu et décision de Kolann du 16/12/2026, « air du
/// désert ») ; celle d'une jungle a l'averse de 18 h.
pub fn famille_du_lieu(biome: &str, famille: Famille, voisins: &[(Famille, f32)]) -> Famille {
    if !eau_des_terres(biome, famille) {
        return famille;
    }
    famille_des_terres(voisins).unwrap_or(famille)
}

/// Le profil lissé d'un lieu, d'après les biomes du lissage (`biome`, température et humidité
/// vanilla, poids) ; `t_voisins` : la température vanilla moyennée. Chaque biome compte pour son
/// poids, avec son propre profil, sauf une rivière ou une plage, qui prend le profil moyen des
/// terres lues autour (« air du désert », décision de Kolann du 16/12/2026) : plus d'oasis sur une
/// rivière du désert, et à la lisière de deux terres le profil glisse avec la part de chacune.
/// Sans terre lue, une eau garde son profil. `None` sans aucun poids positif.
pub fn profil_du_lieu(echantillons: &[(&str, f32, f32, f32)], t_voisins: f32, r: &Reglages) -> Option<Profil> {
    let profils: Vec<(bool, Profil, f32)> = echantillons
        .iter()
        .map(|&(b, tv, hv, p)| (eau_des_terres(b, famille_du_biome(b, tv)), Profil::du_biome(b, tv, hv, t_voisins, r), p))
        .collect();
    let terres: Vec<(Profil, f32)> = echantillons
        .iter()
        .zip(&profils)
        .filter(|((b, tv, _, _), _)| famille_du_biome(b, *tv) != Famille::Ocean)
        .map(|(_, (_, pr, p))| (*pr, *p))
        .collect();
    let air_des_terres = Profil::lisser(&terres);
    let lisses: Vec<(Profil, f32)> = profils
        .iter()
        .map(|&(eau, pr, p)| (if eau { air_des_terres.unwrap_or(pr) } else { pr }, p))
        .collect();
    Profil::lisser(&lisses)
}

/// Ce que la pondération par le temps réel ajoute à la moyenne de la courbe du jour (par degré
/// d'amplitude) et du rayonnement nocturne (par degré de rayonnement), pour le ciel `ciel` (`jour::ecart_moyen_reel`). Le
/// ciel change une fois par jour : la dernière réponse est gardée, par fil (coût par tic).
fn ecarts_reels(ciel: &CielDuJour) -> (f32, f32) {
    thread_local! {
        static DERNIER: std::cell::Cell<Option<(CielDuJour, (f32, f32))>> = const { std::cell::Cell::new(None) };
    }
    DERNIER.with(|d| {
        if let Some((c, e)) = d.get()
            && c == *ciel
        {
            return e;
        }
        let e = (
            jour::ecart_moyen_reel(ciel, courbe_journee),
            jour::ecart_moyen_reel(ciel, |h| -(-courbe_journee(h)).max(0.0)),
        );
        d.set(Some((*ciel, e)));
        e
    })
}

/// L'écart de l'heure solaire `heure` à la moyenne de la saison : la courbe du jour (`amplitude`
/// au plus), et, pour la part claire du ciel `clair` (de 0, couvert, à 1), le rayonnement nocturne
/// `rayonnement` du profil : à découvert et sans nuages, le sol perd sa chaleur ; l'effet croît le
/// soir, culmine avant l'aube (`rayonnement` au plus) et s'efface dans la matinée, sans saut.
///
/// Les normales du §7.2 comprennent le rayonnement aux normales (`RAYONNEMENT_NOCTURNE`). Ce que le
/// coefficient du climat y ajoute est rendu à toute la journée (la moyenne de `max(-c, 0)` sur le
/// jour est 1/π) : la nuit claire est plus froide, l'après-midi clair plus chaud, et la moyenne du
/// jour ne bouge pas. Tout le terme suit `clair` : une averse qui monte en dix minutes ne fait pas
/// sauter l'air.
fn ecart_horaire(heure: f32, amplitude: f32, rayonnement: f32, clair: f32) -> f32 {
    let c = courbe_journee(heure);
    let clair = if clair.is_finite() { clair.clamp(0.0, 1.0) } else { 0.0 };
    let surplus = (rayonnement - RAYONNEMENT_NOCTURNE) / std::f32::consts::PI;
    amplitude * c + clair * (surplus - rayonnement * (-c).max(0.0))
}

/// Écart dû à l'altitude : -1 °C tous les `blocs_par_degre` blocs au-dessus du niveau de la mer.
fn ecart_altitude(y: f64, r: &Reglages) -> f32 {
    if y > r.altitude_mer as f64 {
        -((y - r.altitude_mer as f64) as f32) / r.blocs_par_degre
    } else {
        0.0
    }
}

/// Température du sol profond : la moyenne de l'année du lieu, corrigée de l'altitude ; sous terre,
/// celle de la grotte ; dans le Nether et l'End, celle de la dimension.
pub fn temperature_sol(env: &Environnement, r: &Reglages) -> f32 {
    if matches!(env.famille, Famille::Nether | Famille::End) {
        return env.profil.moyenne;
    }
    if env.sous_terre {
        return temperature_cave(env.y, r);
    }
    env.profil.moyenne + ecart_altitude(env.y, r)
}

/// Une cave tend vers 12 °C ; sous Y 0, +1 °C tous les 8 blocs, jusqu'à 30 °C.
pub fn temperature_cave(y: f64, r: &Reglages) -> f32 {
    let profond = if y < 0.0 { (-y as f32) / 8.0 } else { 0.0 };
    // Le plafond de 30 °C ne ramène pas en dessous d'un réglage plus chaud.
    (r.temperature_cave + profond).min(30.0_f32.max(r.temperature_cave))
}

/// Une source de chaleur ou de froid vue depuis le joueur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceVue {
    pub effet: f32,
    pub portee: f32,
    pub distance: f32,
    /// Blocs pleins entre la source et le joueur.
    pub blocs_interposes: u32,
}

/// Plafonds de la somme des sources. Seule la lave l'atteint : à un bloc d'elle, il fait 50 à 60 °C
/// (Kolann, 14/12/2026 : « il veut qu'il fasse trop chaud à un bloc »), et le principe 2 de la
/// conception admet que la lave tue vite.
pub const SOURCES_MAX: f32 = 50.0;
pub const SOURCES_MIN: f32 = -15.0;

/// Somme des sources, avec décroissance linéaire et atténuation par les blocs pleins (plafond 3).
/// Une même sorte de source (même effet et même portée) ne compte qu'une fois, la plus proche :
/// soixante blocs de lave chauffent comme le plus proche d'entre eux, et deux sortes différentes
/// s'ajoutent, même à effet égal (feu de camp des âmes et glace compactée).
pub fn chaleur_sources(sources: &[SourceVue]) -> f32 {
    let mut par_sorte: Vec<((u32, u32), f32)> = Vec::new();
    for s in sources
        .iter()
        .filter(|s| s.distance < s.portee && s.portee > 0.0)
    {
        let decroissance = 1.0 - s.distance / s.portee;
        // Chaque bloc plein interposé divise l'apport : ÷2 derrière un mur, ÷4 derrière trois.
        let attenuation = (1 + s.blocs_interposes.min(3)) as f32;
        let apport = s.effet * decroissance / attenuation;
        let cle = (s.effet.to_bits(), s.portee.to_bits());
        match par_sorte.iter_mut().find(|(sorte, _)| *sorte == cle) {
            Some((_, garde)) if apport.abs() > garde.abs() => *garde = apport,
            Some(_) => {}
            None => par_sorte.push((cle, apport)),
        }
    }
    par_sorte
        .iter()
        .map(|(_, a)| a)
        .sum::<f32>()
        .clamp(SOURCES_MIN, SOURCES_MAX)
}

/// Ce que vit le joueur, en plus de son environnement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposition {
    pub vent_kmh: f32,
    /// Mouillure de 0 à 1.
    pub mouillure: f32,
    /// Le joueur porte un casque ou un chapeau de paille.
    pub tete_couverte: bool,
    pub dans_eau: bool,
    /// Somme des sources proches (`chaleur_sources`).
    pub sources: f32,
    /// Température intérieure si le joueur est dans une pièce fermée.
    pub interieur: Option<f32>,
}

/// Température de l'eau : 12 °C, +0,5 × (T_amb − 12), plafonnée à 28 °C.
pub fn temperature_eau(t_amb: f32) -> f32 {
    // L'eau liquide ne descend pas sous 0 °C (O8 c).
    (12.0 + 0.5 * (t_amb - 12.0)).clamp(0.0, 28.0)
}

/// Ce qui sépare le ressenti de l'air, poste par poste, pour l'expliquer au joueur. La somme de
/// `depart` et des écarts donne le ressenti.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DetailRessenti {
    /// Point de départ : l'air, l'eau où l'on nage ou la pièce fermée.
    pub depart: f32,
    pub vent: f32,
    pub lourdeur: f32,
    pub soleil: f32,
    pub mouillure: f32,
    pub sources: f32,
    /// Le joueur est dans l'eau : le départ est l'eau, même quand elle est à la température de l'air.
    pub dans_eau: bool,
}

impl DetailRessenti {
    pub fn total(&self) -> f32 {
        self.depart + self.vent + self.lourdeur + self.soleil + self.mouillure + self.sources
    }
}

/// Température ressentie (§4).
pub fn ressentie(env: &Environnement, t_amb: f32, x: &Exposition) -> f32 {
    detail_ressenti(env, t_amb, x).total()
}

/// Le ressenti poste par poste. La mouillure se calcule sur ce que la peau ressent déjà (air,
/// vent, soleil) : des habits trempés refroidissent plus dans le vent.
pub fn detail_ressenti(env: &Environnement, t_amb: f32, x: &Exposition) -> DetailRessenti {
    if x.dans_eau {
        return DetailRessenti {
            depart: temperature_eau(t_amb),
            sources: x.sources * 0.2,
            dans_eau: true,
            ..Default::default()
        };
    }
    // Dans une pièce fermée : plus de vent, de pluie ni de soleil direct. L'appelant passe dans
    // `sources` le rayonnement des feux qui reste à compter en plus de l'air de la pièce (rien avec le
    // modèle simple, qui le met déjà dans la température intérieure).
    if let Some(t_int) = x.interieur {
        return DetailRessenti {
            depart: t_int,
            sources: x.sources,
            mouillure: effet_mouillure(t_int + x.sources, x.mouillure),
            ..Default::default()
        };
    }
    let mut d = DetailRessenti {
        depart: t_amb,
        sources: x.sources,
        ..Default::default()
    };
    let decouvert = env.ciel_visible && !env.sous_terre;
    // Le vent, à découvert (sous les arbres, il ne compte pas) : il refroidit par temps froid, il
    // réchauffe au-delà de 37 °C.
    if decouvert {
        d.vent = effet_du_vent(t_amb, x.vent_kmh);
    }
    // Indice de chaleur.
    if t_amb > 26.0 {
        d.lourdeur = (t_amb - 26.0) * env.humidite.clamp(0.0, 1.0) * 0.5;
    }
    // Soleil direct : +3 °C sous un soleil au zénith, selon sa hauteur réelle (l'hiver à midi, à
    // 21°, un peu plus de 1 °C).
    if decouvert && !env.precipitation && !x.tete_couverte {
        d.soleil = 3.0 * force_soleil(env);
    }
    d.mouillure = effet_mouillure(t_amb + d.vent + d.lourdeur + d.soleil, x.mouillure);
    d
}

/// Force du soleil sur ce lieu, de 0 (nuit) à 1 (zénith) : le sinus de sa hauteur réelle
/// (`jour::force_soleil`, la seule règle). Sous les tropiques, le soleil reste haut toute l'année :
/// la course du jour du jeu (au zénith à midi).
pub fn force_soleil(env: &Environnement) -> f32 {
    force_soleil_a(env, env.heure)
}

/// La même, à l'heure solaire `heure` du même jour.
pub fn force_soleil_a(env: &Environnement, heure: f32) -> f32 {
    let ciel = if env.famille.chaleur_tropicale() { CielDuJour::du_jeu() } else { env.ciel };
    jour::force_soleil(&ciel, heure)
}

/// Écart dû au vent (négatif), d'après l'indice de refroidissement éolien de Météo-France et
/// d'Environnement Canada : à 0 °C et 30 km/h, on ressent -6,5 °C. La formule vaut sous 10 °C ; son
/// effet s'efface de 5 à 15 °C pour ne pas sauter d'un coup.
pub fn refroidissement_eolien(t: f32, vent_kmh: f32) -> f32 {
    // Un NaN (vent ou air) ne compte pour rien.
    if vent_kmh.is_nan() || t.is_nan() || vent_kmh <= 0.0 || t >= 15.0 {
        return 0.0;
    }
    // La formule vaut à partir de 4,8 km/h ; en dessous, son effet décroît jusqu'à l'air calme.
    let v = vent_kmh.clamp(4.8, 90.0).powf(0.16);
    let calme = (vent_kmh / 4.8).min(1.0);
    let indice = 13.12 + 0.6215 * t - 11.37 * v + 0.3965 * t * v;
    let fondu = ((15.0 - t) / 10.0).clamp(0.0, 1.0);
    (indice - t).min(0.0) * fondu * calme
}

/// Température de la peau (°C) : un vent plus chaud qu'elle réchauffe au lieu de refroidir.
pub const PEAU: f32 = 37.0;

/// Brûlure du vent au plus (°C), écart à la peau qui la donne en entier (air à 57 °C), et vent de
/// tempête qui la donne en entier (le plus fort, 200 km/h ; la tempête commence à 90 km/h).
pub const BRULURE_MAX: f32 = 20.0;
pub const ECART_BRULURE_MAX: f32 = 20.0;

/// Écart dû à un vent plus chaud que la peau (positif), au-delà de `PEAU`. Kolann : « une tempête
/// avec une température au-delà de 37° réchauffe au lieu de refroidir », « de 0 à +20° en fonction
/// de delta T (37) et de la force du vent de 90 à 200 km/h ». Seule une tempête brûle : rien sous
/// 90 km/h, puis en proportion du vent jusqu'à 200 km/h, et de l'écart à 37 °C jusqu'à 20 °C.
/// À 45 °C : +4 °C à 145 km/h, +8 °C à 200 km/h ; +20 °C à 57 °C et 200 km/h.
pub fn vent_brulant(t: f32, vent_kmh: f32) -> f32 {
    use crate::domaine::vent::{SEUIL_KMH, TEMPETE_MAX_KMH};
    if vent_kmh.is_nan() || t.is_nan() || vent_kmh <= SEUIL_KMH || t <= PEAU {
        return 0.0;
    }
    let ecart = ((t - PEAU) / ECART_BRULURE_MAX).min(1.0);
    let force = ((vent_kmh - SEUIL_KMH) / (TEMPETE_MAX_KMH - SEUIL_KMH)).min(1.0);
    BRULURE_MAX * ecart * force
}

/// Ce que le vent change au ressenti : le refroidissement éolien par temps froid, la brûlure du vent
/// au-delà de 37 °C, rien entre les deux.
pub fn effet_du_vent(t: f32, vent_kmh: f32) -> f32 {
    refroidissement_eolien(t, vent_kmh) + vent_brulant(t, vent_kmh)
}

/// Des vêtements trempés isolent mal : -6 °C trempé jusqu'à 10 °C, l'effet s'efface jusqu'à
/// 24 °C ; au-dessus de 28 °C, l'eau qui s'évapore rafraîchit, jusqu'à -4 °C trempé. Sans saut.
pub fn effet_mouillure(t: f32, mouillure: f32) -> f32 {
    let m = mouillure.clamp(0.0, 1.0);
    let froid = ((24.0 - t) / 14.0).clamp(0.0, 1.0);
    let evaporation = ((t - 28.0) / 4.0).clamp(0.0, 1.0);
    -m * (6.0 * froid + 4.0 * evaporation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domaine::reglages::Difficulte;
    use crate::domaine::saisons::date;

    #[test]
    fn la_moyenne_reelle_du_jour_reste_la_normale_de_la_saison() {
        // D3 : pondérée par le temps réel (une heure de nuit d'hiver dure plus), la moyenne de l'air
        // sur un jour est celle du jour du jeu, c'est-à-dire la normale du §7.2.
        use crate::domaine::jour::{CielDuJour, ReglageJour, poids_reel};
        let r = Reglages::default();
        let meteo = MeteoJour::default();
        let reglage = ReglageJour::de(&r);
        for (jour, clair) in [(98, true), (42, true), (98, false), (14, true)] {
            let d = date(jour, 0.5, 28);
            let mut env = Environnement::exemple();
            env.ciel_visible = clair;
            let moyenne = |env: &mut Environnement, ciel: CielDuJour| {
                env.ciel = ciel;
                let (mut somme, mut poids) = (0.0, 0.0);
                for i in 0..96 {
                    env.heure = (i as f32 + 0.5) / 4.0;
                    let p = poids_reel(&ciel, env.heure);
                    somme += ambiante(env, &d, &meteo, &r) * p;
                    poids += p;
                }
                somme / poids
            };
            let vraie = moyenne(&mut env, CielDuJour::du_jour(jour, &reglage));
            let du_jeu = moyenne(&mut env, CielDuJour::du_jeu());
            assert!((vraie - du_jeu).abs() < 0.05, "jour {jour}, ciel clair {clair} : {vraie} contre {du_jeu}");
        }
        // Sans compensation, l'hiver aurait perdu plus d'un demi-degré.
        let hiver = CielDuJour::du_jour(98, &reglage);
        let (courbe, nuit) = ecarts_reels(&hiver);
        let p = Environnement::exemple().profil;
        assert!(courbe * p.amplitude + nuit * p.rayonnement < -0.5);
    }

    #[test]
    fn il_neige_ici_sous_un_degre_d_air_pendant_une_precipitation() {
        assert!(neige_ici(true, -2.0));
        assert!(neige_ici(true, 0.9), "une plaine tempérée à +0,9 °C a sa neige (C4)");
        assert!(!neige_ici(true, SEUIL_NEIGE), "à +1 °C, il pleut");
        assert!(!neige_ici(false, -10.0), "sans précipitation, rien ne tombe");
        assert!(!neige_ici(true, f32::NAN), "un air illisible ne fait pas neiger");
        // Le biome froid ne fait que rafraîchir moins : il ne fait pas neiger.
        assert!(precipitation_de_biome_froid(true, 0.1));
        assert!(!precipitation_de_biome_froid(false, 0.1));
    }

    #[test]
    fn le_soleil_donne_de_jour_sous_le_ciel_sans_precipitation() {
        assert!(soleil(true, 12.0, false));
        assert!(!soleil(false, 12.0, false), "sous un toit");
        assert!(!soleil(true, 22.0, false), "la nuit");
        assert!(!soleil(true, 12.0, true), "sous la pluie ou la neige");
    }

    #[test]
    fn un_lac_de_lave_chauffe_sans_tuer() {
        let lave = |d: f32| SourceVue {
            effet: 25.0,
            portee: 5.0,
            distance: d,
            blocs_interposes: 0,
        };
        let lac: Vec<SourceVue> = (0..60)
            .map(|i| lave(4.0 + (i % 10) as f32 * 0.09))
            .collect();
        let une = chaleur_sources(&[lave(4.0)]);
        assert!(
            (chaleur_sources(&lac) - une).abs() < 1e-4,
            "soixante blocs comptent comme le plus proche"
        );
        let tout: Vec<SourceVue> = (0..10)
            .map(|i| SourceVue {
                effet: 25.0 + i as f32,
                portee: 5.0,
                distance: 0.5,
                blocs_interposes: 0,
            })
            .collect();
        assert_eq!(chaleur_sources(&tout), SOURCES_MAX);
        let feu = SourceVue {
            effet: 10.0,
            portee: 6.0,
            distance: 3.0,
            blocs_interposes: 0,
        };
        assert!(
            (chaleur_sources(&[feu, lave(4.0)]) - (5.0 + une)).abs() < 1e-4,
            "deux sortes s'ajoutent"
        );
    }

    /// Réglages des tests : climat aux normales réelles (×1).
    fn r() -> Reglages {
        Reglages::aux_normales()
    }

    fn moyenne(biome: &str, t: f32) -> f32 {
        Profil::du_biome(biome, t, 0.5, t, &r()).moyenne
    }

    #[test]
    fn les_moyennes_annuelles_suivent_les_normales() {
        assert!((moyenne("minecraft:forest", 0.7) - 11.5).abs() < 1e-4);
        assert!((moyenne("minecraft:plains", 0.8) - 12.5).abs() < 1e-4);
        assert!((moyenne("minecraft:taiga", 0.25) - 4.0).abs() < 1e-4);
        // Entre deux points de la table.
        assert!((moyenne("minecraft:birch_forest", 0.6) - 9.75).abs() < 1e-4);
        assert_eq!(moyenne("minecraft:frozen_peaks", -2.0), -12.0);
        // Un biome de mod chaud classé tempéré continue de monter au-delà de 1.
        assert!((moyenne("mod:volcanic_plain", 1.5) - 20.5).abs() < 1e-4);
        assert_eq!(moyenne("minecraft:desert", 2.0), 25.0);
        assert_eq!(moyenne("minecraft:badlands", 2.0), 17.0);
        assert_eq!(moyenne("minecraft:jungle", 0.95), 26.0);
        assert_eq!(moyenne("minecraft:savanna", 2.0), 26.0);
        assert_eq!(moyenne("minecraft:ocean", 0.5), 13.0);
        assert_eq!(moyenne("minecraft:warm_ocean", 0.5), 25.0);
        assert_eq!(moyenne("minecraft:lukewarm_ocean", 0.5), 19.0);
        assert_eq!(moyenne("minecraft:cold_ocean", 0.5), 7.0);
        assert_eq!(moyenne("minecraft:deep_frozen_ocean", 0.0), -3.0);
        // Une rivière prend la moyenne des terres voisines, pas son 0,5 vanilla.
        assert!(
            (Profil::du_biome("minecraft:river", 0.5, 0.5, 0.7, &r()).moyenne - 11.5).abs() < 1e-4
        );
        // Un biome de mod dont le nom contient « ocean » sans finir par lui reste une terre.
        assert_eq!(
            Profil::du_biome("mod:oceanside_meadow", 0.8, 0.4, 0.8, &r()).amplitude,
            6.0
        );
    }

    /// Lisière plaine / désert, échantillonnée comme `jeu::lecture::climat` (centre ×2, quatre
    /// voisins à 32 blocs) : chaque pas vers le désert change un seul échantillon, soit un sixième
    /// de l'écart (12,5 °C / 6, moins de 2,5 °C), alors qu'un biome seul sauterait de 12,5 °C.
    #[test]
    fn une_lisiere_ne_fait_pas_sauter_la_temperature() {
        let plaine = Profil::du_biome("minecraft:plains", 0.8, 0.4, 0.8, &r());
        let desert = Profil::du_biome("minecraft:desert", 2.0, 0.0, 2.0, &r());
        let mut avant = plaine.moyenne;
        for n in 0..=6 {
            // n poids de désert sur 6.
            let p = Profil::lisser(&[(desert, n as f32), (plaine, (6 - n) as f32)]).unwrap();
            assert!(
                (p.moyenne - avant).abs() <= 2.5,
                "{} -> {}",
                avant,
                p.moyenne
            );
            assert!(
                p.saisons
                    .iter()
                    .zip(plaine.saisons)
                    // Au pire, l'hiver du désert (-12) contre celui de la plaine (-7).
                    .all(|(a, b)| (a - b).abs() <= 5.0)
            );
            avant = p.moyenne;
        }
        // Taïga et forêt : les saisons se fondent autour du seuil de 0,3.
        let a = Profil::du_biome("mod:a", 0.299, 0.8, 0.299, &r());
        let b = Profil::du_biome("mod:b", 0.301, 0.8, 0.301, &r());
        assert!(
            (a.saisons[3] - b.saisons[3]).abs() < 0.1,
            "{} / {}",
            a.saisons[3],
            b.saisons[3]
        );
        assert!(Profil::lisser(&[]).is_none());
    }

    #[test]
    fn la_nuit_claire_refroidit_mais_pas_sous_les_nuages() {
        let r = r();
        let mut env = Environnement::exemple();
        env.heure = 5.0;
        let clair = ambiante(&env, &date(14, 0.0, 28), &MeteoJour::default(), &r);
        let nuages = MeteoJour {
            ciel: crate::domaine::meteo::Ciel::Brouillard,
            ..MeteoJour::default()
        };
        assert!(ambiante(&env, &date(14, 0.0, 28), &nuages, &r) > clair + 4.0);
        // Météo coupée mais pluie vanilla : couvert quand même, pas de rayonnement.
        let mut sans_meteo = r.clone();
        sans_meteo.modules.meteo = false;
        let mut pluie = env.clone();
        pluie.precipitation = true;
        assert!(
            ambiante(
                &pluie,
                &date(14, 0.0, 28),
                &MeteoJour::default(),
                &sans_meteo
            ) > clair + 3.0
        );
        // Sous les arbres, pas de rayonnement.
        env.ciel_visible = false;
        assert!(
            (ambiante(&env, &date(14, 0.0, 28), &MeteoJour::default(), &r) - clair - 2.0).abs()
                < 1e-3
        );
    }

    /// Une forêt (température vanilla 0,7, humidité 0,8) au fil de l'année, par ciel clair, à 2 °C
    /// près : les normales d'un massif forestier du centre de la France, sauf un hiver franc d'Europe
    /// centrale (décisions de Kolann du 16/12/2026 : neige en forêt tempérée, ramener l'été).
    #[test]
    fn la_foret_francaise_suit_les_normales() {
        let foret = |jour: i64, heure: f32| {
            let mut env = Environnement::du_biome("minecraft:forest", 0.7, 0.8);
            env.heure = heure;
            ambiante(&env, &date(jour, 0.0, 28), &MeteoJour::default(), &r())
        };
        let pres =
            |v: f32, attendu: f32| assert!((v - attendu).abs() <= 2.0, "{v} au lieu de {attendu}");
        // Cœur du printemps (avril) : 16 l'après-midi, 4 au petit matin.
        pres(foret(14, 14.0), 16.0);
        pres(foret(14, 5.0), 4.5);
        // Début du printemps (mars) : 10 l'après-midi, gelée à l'aube.
        pres(foret(0, 14.0), 10.0);
        pres(foret(0, 5.0), -1.0);
        // Cœur de l'été (juillet), ramené à ses normales : 24 et 13.
        pres(foret(42, 14.0), 24.0);
        pres(foret(42, 5.0), 13.0);
        // Cœur de l'hiver (janvier) : 4 l'après-midi, -7 à l'aube claire.
        pres(foret(98, 14.0), 4.0);
        pres(foret(98, 5.0), -7.0);
    }

    /// Revue E5 : l'aube attendue est celle d'un ciel clair à 5 h, quelle que soit l'heure ou la
    /// pluie du moment ; l'hiver doux (E9) la relève.
    #[test]
    fn l_aube_attendue_est_claire_et_suit_l_hiver_choisi() {
        let mut env = Environnement::du_biome("minecraft:forest", 0.7, 0.8);
        env.heure = 14.0;
        env.precipitation = true;
        env.ciel_visible = false;
        let hiver = date(98, 0.0, 28);
        let a = aube(&env, &hiver, &MeteoJour::default(), &r());
        let mut clair = Environnement::du_biome("minecraft:forest", 0.7, 0.8);
        clair.heure = HEURE_AUBE;
        assert_eq!(a, ambiante(&clair, &hiver, &MeteoJour::default(), &r()));
        assert!((a + 7.0).abs() <= 2.0, "{a}");
        let doux = Reglages { hiver_tempere_doux: true, ..r() };
        let env_doux = Environnement::du_biome_regle("minecraft:forest", 0.7, 0.8, &doux);
        let a_doux = aube(&env_doux, &hiver, &MeteoJour::default(), &doux);
        assert!(a_doux > a + 3.0, "{a_doux} contre {a}");
        // Une vague de froid compte.
        let vague = MeteoJour { vague: -8.0, ..MeteoJour::default() };
        assert!(aube(&env, &hiver, &vague, &r()) < a - 5.0);
    }

    #[test]
    fn la_pluie_de_printemps_reste_fraiche_sans_geler() {
        let mut env = Environnement::du_biome("minecraft:forest", 0.7, 0.8);
        env.heure = 5.0;
        env.precipitation = true;
        env.orage = true;
        let orage = MeteoJour {
            ciel: crate::domaine::meteo::Ciel::Orage,
            ..MeteoJour::default()
        };
        // Au cœur du printemps : au début, depuis l'hiver franc du 16/12/2026, l'aube d'un orage
        // est vers 0 °C, et il peut neiger.
        let t = ambiante(&env, &date(14, 0.0, 28), &orage, &r());
        assert!(
            (2.0..=7.0).contains(&t),
            "aube d'orage au cœur du printemps : {t}"
        );
    }

    #[test]
    fn la_journee_a_son_minimum_avant_l_aube_et_son_maximum_l_apres_midi() {
        assert!((courbe_journee(5.0) + 1.0).abs() < 1e-4);
        assert!((courbe_journee(14.0) - 1.0).abs() < 1e-4);
        assert!(courbe_journee(9.0) > courbe_journee(6.0));
        assert!(courbe_journee(20.0) < courbe_journee(16.0));
    }

    #[test]
    fn la_montagne_est_plus_froide() {
        let d = date(10, 0.5, 28);
        let m = MeteoJour::default();
        let mut env = Environnement::exemple();
        env.y = 63.0;
        let bas = ambiante(&env, &d, &m, &r());
        env.y = 198.0;
        let haut = ambiante(&env, &d, &m, &r());
        assert!((bas - haut - 9.0).abs() < 1e-3);
    }

    #[test]
    fn la_cave_reste_a_12_degres_toute_l_annee() {
        let mut env = Environnement::exemple();
        env.sous_terre = true;
        env.profondeur = 1.0;
        env.y = 30.0;
        for j in [0, 40, 98] {
            assert_eq!(
                ambiante(&env, &date(j, 0.0, 28), &MeteoJour::default(), &r()),
                12.0
            );
        }
        assert_eq!(temperature_cave(-64.0, &r()), 20.0);
        assert_eq!(temperature_cave(-400.0, &r()), 30.0);
    }

    #[test]
    fn une_tempete_glace_a_decouvert_et_plafonne() {
        // Quatrième passe du lot « vent » : la tempête compte dans le ressenti, au plus comme 90 km/h.
        let mut env = Environnement::exemple();
        env.heure = 0.0;
        let tempete = Exposition { vent_kmh: 182.0, ..Default::default() };
        let a_90 = Exposition { vent_kmh: 90.0, ..Default::default() };
        assert_eq!(ressentie(&env, -10.0, &tempete), ressentie(&env, -10.0, &a_90));
        // Table de Météo-France : -10 °C et 90 km/h se ressentent vers -25 °C.
        assert!((ressentie(&env, -10.0, &tempete) + 24.7).abs() < 0.5, "{}", ressentie(&env, -10.0, &tempete));
        // À l'abri ou sous les arbres, rien.
        env.ciel_visible = false;
        assert_eq!(ressentie(&env, -10.0, &tempete), -10.0);
    }

    #[test]
    fn au_dela_de_37_degres_le_vent_rechauffe() {
        assert_eq!(effet_du_vent(37.0, 182.0), 0.0, "à la température de la peau, rien");
        assert_eq!(effet_du_vent(25.0, 182.0), 0.0, "entre 15 et 37 °C, rien");
        let proche = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert_eq!(effet_du_vent(45.0, 90.0), 0.0, "la tempête commence à 90 km/h : rien avant");
        assert_eq!(effet_du_vent(45.0, 60.0), 0.0, "le vent du jour ne brûle pas");
        assert!(proche(effet_du_vent(45.0, 145.0), 4.0), "à 45 °C, +4 °C à mi-tempête");
        assert!(proche(effet_du_vent(45.0, 200.0), 8.0), "+8 °C au plus fort");
        assert!(proche(effet_du_vent(57.0, 200.0), 20.0), "+20 °C au plus");
        assert!(proche(effet_du_vent(80.0, 500.0), 20.0), "jamais plus de 20 °C");
        assert!(proche(effet_du_vent(47.0, 145.0), 5.0));
        assert!((effet_du_vent(37.01, 200.0)).abs() < 0.02, "sans saut à 37 °C");
        assert!(effet_du_vent(45.0, 90.5) < 0.1, "sans saut à 90 km/h");
        assert_eq!(effet_du_vent(f32::NAN, 150.0), 0.0);
        assert_eq!(effet_du_vent(45.0, f32::NAN), 0.0);
        assert!(proche(effet_du_vent(f32::INFINITY, 200.0), 20.0), "borné");
        assert!(effet_du_vent(-10.0, 90.0) < -10.0);
        // Jusqu'à 37 °C, le froid du vent ne change pas.
        for t in (-40..=37).step_by(3) {
            for v in [0.0, 3.0, 4.8, 20.0, 60.0, 90.0, 182.0] {
                assert_eq!(effet_du_vent(t as f32, v), refroidissement_eolien(t as f32, v), "{t} °C, {v} km/h");
            }
        }
        // À découvert seulement, comme le refroidissement.
        let mut env = Environnement::exemple();
        env.humidite = 0.0;
        let x = Exposition { vent_kmh: 182.0, ..Exposition::default() };
        env.ciel_visible = true;
        assert!((detail_ressenti(&env, 45.0, &x).vent - 8.0 * 92.0 / 110.0).abs() < 1e-4);
        env.ciel_visible = false;
        assert_eq!(detail_ressenti(&env, 45.0, &x).vent, 0.0, "sous un toit ou des arbres");
    }

    #[test]
    fn le_vent_suit_l_indice_de_refroidissement() {
        let mut env = Environnement::exemple();
        env.heure = 0.0;
        let x = Exposition {
            vent_kmh: 40.0,
            ..Default::default()
        };
        // Table de Météo-France : -10 °C et 40 km/h se ressentent vers -21 °C.
        assert!((ressentie(&env, -10.0, &x) + 20.8).abs() < 0.1);
        // Sous les arbres, pas de vent.
        env.ciel_visible = false;
        assert_eq!(ressentie(&env, -10.0, &x), -10.0);
        // L'effet s'efface sans saut vers 15 °C.
        assert_eq!(refroidissement_eolien(15.0, 40.0), 0.0);
        assert!(refroidissement_eolien(14.9, 40.0).abs() < 0.1);
        assert!(refroidissement_eolien(5.0, 40.0) < -4.0);
        // Ni saut autour de 4,8 km/h, ni effet par air calme.
        assert_eq!(refroidissement_eolien(-10.0, 0.0), 0.0);
        assert!(
            (refroidissement_eolien(-10.0, 4.79) - refroidissement_eolien(-10.0, 4.81)).abs()
                < 0.05
        );
        let mut avant = 0.0;
        for i in 1..=100 {
            let v = refroidissement_eolien(-10.0, i as f32 * 0.1);
            assert!((v - avant).abs() < 0.2, "saut à {} km/h", i as f32 * 0.1);
            avant = v;
        }
    }

    #[test]
    fn le_detail_explique_tout_l_ecart() {
        let mut env = Environnement::exemple();
        env.heure = 5.0;
        let x = Exposition {
            vent_kmh: 30.0,
            mouillure: 1.0,
            sources: 2.0,
            ..Default::default()
        };
        let d = detail_ressenti(&env, 5.0, &x);
        assert_eq!(d.depart, 5.0);
        assert!(d.vent < -4.0 && d.mouillure == -6.0 && d.soleil == 0.0 && d.sources == 2.0);
        assert!((d.total() - ressentie(&env, 5.0, &x)).abs() < 1e-6);
        assert_eq!(refroidissement_eolien(5.0, f32::NAN), 0.0);
        assert_eq!(refroidissement_eolien(f32::NAN, 30.0), 0.0);
    }

    #[test]
    fn la_mouillure_ne_saute_pas() {
        let mut avant = effet_mouillure(-20.0, 1.0);
        assert_eq!(avant, -6.0);
        for i in 1..=700 {
            let v = effet_mouillure(-20.0 + i as f32 * 0.1, 1.0);
            assert!(
                (v - avant).abs() < 0.2,
                "saut à {} °C",
                -20.0 + i as f32 * 0.1
            );
            avant = v;
        }
        assert_eq!(effet_mouillure(26.0, 1.0), 0.0);
        assert_eq!(effet_mouillure(40.0, 1.0), -4.0);
    }

    #[test]
    fn la_jungle_a_32_degres_se_ressent_vers_35() {
        let mut env = Environnement::exemple();
        env.humidite = 0.9;
        env.ciel_visible = false;
        let t = ressentie(&env, 32.0, &Exposition::default());
        assert!((t - 34.7).abs() < 0.1, "{t}");
    }

    #[test]
    fn le_soleil_chauffe_sauf_sous_un_chapeau() {
        let env = Environnement::exemple();
        let nu = ressentie(&env, 20.0, &Exposition::default());
        let chapeau = ressentie(
            &env,
            20.0,
            &Exposition {
                tete_couverte: true,
                ..Default::default()
            },
        );
        assert_eq!(nu - chapeau, 3.0);
    }

    #[test]
    fn l_eau_glacee_est_le_pire_endroit() {
        let env = Environnement::exemple();
        let t = ressentie(
            &env,
            -10.0,
            &Exposition {
                dans_eau: true,
                ..Default::default()
            },
        );
        assert_eq!(t, 1.0);
        assert_eq!(temperature_eau(60.0), 28.0);
    }

    #[test]
    fn les_sources_decroissent_et_sont_attenuees() {
        let feu = SourceVue {
            effet: 10.0,
            portee: 6.0,
            distance: 0.0,
            blocs_interposes: 0,
        };
        assert_eq!(chaleur_sources(&[feu]), 10.0);
        assert_eq!(
            chaleur_sources(&[SourceVue {
                distance: 3.0,
                ..feu
            }]),
            5.0
        );
        assert_eq!(
            chaleur_sources(&[SourceVue {
                blocs_interposes: 1,
                ..feu
            }]),
            5.0
        );
        assert_eq!(
            chaleur_sources(&[SourceVue {
                blocs_interposes: 9,
                ..feu
            }]),
            2.5
        );
        assert_eq!(
            chaleur_sources(&[SourceVue {
                distance: 7.0,
                ..feu
            }]),
            0.0
        );
    }

    #[test]
    fn un_reglage_de_cave_chaud_n_est_pas_rabote() {
        let chaude = Reglages { temperature_cave: 40.0, ..Reglages::default() };
        assert_eq!(temperature_cave(10.0, &chaude), 40.0);
        assert_eq!(temperature_cave(-80.0, &chaude), 40.0);
        // Réglage ordinaire : le plafond de 30 °C tient toujours en profondeur.
        assert_eq!(temperature_cave(-400.0, &Reglages::default()), 30.0);
    }

    #[test]
    fn deux_sources_de_meme_effet_mais_de_sortes_differentes_s_ajoutent() {
        // Feu de camp des âmes (-6, portée 5) et glace compactée (-6, portée 4).
        let ame = SourceVue { effet: -6.0, portee: 5.0, distance: 0.0, blocs_interposes: 0 };
        let glace = SourceVue { effet: -6.0, portee: 4.0, distance: 0.0, blocs_interposes: 0 };
        assert_eq!(chaleur_sources(&[ame, glace]), -12.0);
        assert_eq!(chaleur_sources(&[ame, ame]), -6.0);
    }

    #[test]
    fn l_air_passe_peu_a_peu_a_celui_de_la_cave() {
        let r = Reglages::default();
        let date = crate::domaine::saisons::date(0, 0.5, r.jours_par_saison);
        let m = MeteoJour::default();
        let mut env = Environnement::du_biome("minecraft:desert", 2.0, 0.0);
        let dehors = ambiante(&env, &date, &m, &r);
        env.profondeur = 0.5;
        let entree = ambiante(&env, &date, &m, &r);
        env.profondeur = 1.0;
        let cave = ambiante(&env, &date, &m, &r);
        assert!((entree - (dehors + cave) / 2.0).abs() < 0.01, "O7 : {dehors} {entree} {cave}");
    }

    /// Réglages au coefficient `k` pour les saisons et pour le jour et la nuit.
    fn au_coefficient(k: f32) -> Reglages {
        Reglages { amplitude_saisons: Some(k), amplitude_jour_nuit: Some(k), ..Reglages::default() }
    }

    #[test]
    fn le_coefficient_du_climat_ne_bouge_pas_la_moyenne_de_l_annee() {
        let meteo = MeteoJour::default();
        // Ciel clair toute la journée, tropiques compris (leurs averses couvrent l'après-midi et
        // décalent un peu la moyenne : c'est la pluie, pas le coefficient).
        let mut clair = r();
        clair.modules.meteo = false;
        for (biome, t, h) in [
            ("minecraft:plains", 0.8, 0.4),
            ("minecraft:taiga", 0.25, 0.8),
            ("minecraft:desert", 2.0, 0.0),
            ("minecraft:jungle", 0.95, 0.9),
            ("minecraft:ocean", 0.5, 0.5),
        ] {
            let moyenne_annee = |k: f32| {
                let mut env = Environnement::du_biome_regle(biome, t, h, &au_coefficient(k));
                let (mut somme, mut n) = (0.0, 0.0);
                for jour in 0..112 {
                    for i in 0..48 {
                        env.heure = (i as f32 + 0.5) / 2.0;
                        let d = date(jour, env.heure / 24.0, 28);
                        somme += ambiante(&env, &d, &meteo, &clair);
                        n += 1.0;
                    }
                }
                somme / n
            };
            // Jusqu'à ×1,4 (difficile) : au-delà, le désert touche la borne de 60 °C (`AIR_SURFACE_MAX`).
            let a = moyenne_annee(1.0);
            for k in [1.2, 1.4, 0.5] {
                let b = moyenne_annee(k);
                assert!((a - b).abs() < 0.1, "{biome} : {a} à x1, {b} à x{k}");
            }
        }
    }

    #[test]
    fn le_coefficient_du_climat_creuse_l_hiver_et_chauffe_l_ete() {
        let meteo = MeteoJour::default();
        let plaine = |k: f32, jour: i64, heure: f32| {
            let mut env = Environnement::du_biome_regle("minecraft:plains", 0.8, 0.4, &au_coefficient(k));
            env.heure = heure;
            ambiante(&env, &date(jour, 0.0, 28), &meteo, &r())
        };
        // Matin d'hiver (cœur de janvier, 5 h) et après-midi d'été (cœur de juillet, 14 h), à ×1
        // (facile), ×1,2 (normale) et ×1,4 (difficile).
        let (hiver1, ete1) = (plaine(1.0, 98, 5.0), plaine(1.0, 42, 14.0));
        let (hiver12, ete12) = (plaine(1.2, 98, 5.0), plaine(1.2, 42, 14.0));
        let (hiver14, ete14) = (plaine(1.4, 98, 5.0), plaine(1.4, 42, 14.0));
        assert!(hiver14 < hiver12 && hiver12 < hiver1, "{hiver1} {hiver12} {hiver14}");
        assert!(ete14 > ete12 && ete12 > ete1, "{ete1} {ete12} {ete14}");
        // Les écarts croissent avec le coefficient : ×1,4 creuse l'aube d'hiver de plus de 5 °C
        // (-2,6 à -8,5 °C au calcul du compte rendu).
        assert!(hiver1 - hiver14 > 5.0, "{hiver1} -> {hiver14}");
        // La difficulté par défaut (normale, `moderee`) est ×1,2 ; facile ×1, difficile ×1,4.
        for (difficulte, attendu) in [(Difficulte::Moderee, hiver12), (Difficulte::Accessible, hiver1), (Difficulte::Exigeante, hiver14)] {
            let regle = Reglages { difficulte, ..Reglages::default() };
            let mut env = Environnement::du_biome_regle("minecraft:plains", 0.8, 0.4, &regle);
            env.heure = 5.0;
            assert!((ambiante(&env, &date(98, 0.0, 28), &meteo, &r()) - attendu).abs() < 1e-4, "{difficulte:?}");
        }
        assert_eq!(Reglages::default().difficulte, Difficulte::Moderee);
    }

    #[test]
    fn la_compensation_du_temps_reel_tient_a_tout_coefficient() {
        // D3 : à ×1,8 aussi, la moyenne pondérée par le temps réel est celle du jour du jeu.
        use crate::domaine::jour::{CielDuJour, ReglageJour, poids_reel};
        let r = Reglages::default();
        let meteo = MeteoJour::default();
        let reglage = ReglageJour::de(&r);
        for jour in [98, 42, 14] {
            let d = date(jour, 0.5, 28);
            let mut env = Environnement::du_biome_regle("minecraft:plains", 0.8, 0.4, &au_coefficient(1.8));
            let moyenne = |env: &mut Environnement, ciel: CielDuJour| {
                env.ciel = ciel;
                let (mut somme, mut poids) = (0.0, 0.0);
                for i in 0..96 {
                    env.heure = (i as f32 + 0.5) / 4.0;
                    let p = poids_reel(&ciel, env.heure);
                    somme += ambiante(env, &d, &meteo, &r) * p;
                    poids += p;
                }
                somme / poids
            };
            let vraie = moyenne(&mut env, CielDuJour::du_jour(jour, &reglage));
            let du_jeu = moyenne(&mut env, CielDuJour::du_jeu());
            assert!((vraie - du_jeu).abs() < 0.1, "jour {jour} : {vraie} contre {du_jeu}");
        }
    }

    #[test]
    fn le_nether_l_end_et_la_cave_ignorent_le_coefficient() {
        let meteo = MeteoJour::default();
        let d = date(98, 0.0, 28);
        for (biome, t) in [("minecraft:nether_wastes", 2.0), ("minecraft:the_end", 0.5)] {
            let a = ambiante(&Environnement::du_biome_regle(biome, t, 0.0, &au_coefficient(1.0)), &d, &meteo, &r());
            let b = ambiante(&Environnement::du_biome_regle(biome, t, 0.0, &au_coefficient(3.0)), &d, &meteo, &r());
            assert_eq!(a, b, "{biome}");
        }
        let mut cave = Environnement::du_biome_regle("minecraft:plains", 0.8, 0.4, &au_coefficient(3.0));
        cave.profondeur = 1.0;
        cave.y = 30.0;
        assert_eq!(ambiante(&cave, &d, &meteo, &r()), 12.0);
        // La mer aussi s'écarte (été plus chaud), sa moyenne restant la même.
        let mer = |k| Profil::du_biome("minecraft:ocean", 0.5, 0.5, 0.5, &au_coefficient(k));
        assert!((mer(1.8).saisons[1] - 4.0 * 1.8).abs() < 1e-4 && (mer(1.8).amplitude - 2.5 * 1.8).abs() < 1e-4);
        assert!((amplifier_saisons([-0.5, 8.0, 1.0, -7.0], 2.0).iter().sum::<f32>() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn l_air_de_surface_reste_entre_moins_70_et_60_degres() {
        let meteo = MeteoJour::default();
        let ete = date(42, 0.0, 28);
        // Le désert au plus fort réglage (×2) : 65 °C au calcul, borné à 60.
        let mut desert = Environnement::du_biome_regle("minecraft:desert", 2.0, 0.0, &au_coefficient(2.0));
        desert.heure = 14.0;
        assert_eq!(ambiante(&desert, &ete, &meteo, &r()), AIR_SURFACE_MAX);
        // Une moyenne de biome extrême (réglage `[biomes]`) aussi, dans les deux sens.
        for (t, borne) in [(500.0, AIR_SURFACE_MAX), (-500.0, AIR_SURFACE_MIN)] {
            let mut regle = r();
            regle.biomes.insert("minecraft:plains".into(), t);
            let env = Environnement::du_biome_regle("minecraft:plains", 0.8, 0.4, &regle);
            assert_eq!(ambiante(&env, &ete, &meteo, &regle), borne);
        }
        // Le Nether garde sa température réglée : la borne est celle de l'air de surface.
        let mut regle = r();
        regle.temperature_nether = 80.0;
        let nether = Environnement::du_biome_regle("minecraft:nether_wastes", 2.0, 0.0, &regle);
        assert_eq!(ambiante(&nether, &ete, &meteo, &regle), 80.0);
    }

    #[test]
    fn sous_les_tropiques_l_averse_rafraichit_l_air_sans_saut() {
        // Revue C : la pluie pèse sur l'air avec la force de l'image (montée de dix minutes).
        let meteo = MeteoJour::default();
        let d = date(3, 0.0, 28);
        let mut env = Environnement::du_biome("minecraft:jungle", 0.95, 0.9);
        let mut a = |h: f32| {
            env.heure = h;
            ambiante(&env, &d, &meteo, &r())
        };
        let (avant, debut, plein) = (a(17.99), a(18.02), a(18.5));
        assert!((debut - avant).abs() < 0.6, "{avant} -> {debut}");
        // Sous l'averse : -1,5 °C de pluie et un écart du jour réduit de moitié.
        assert!(plein < avant - 1.5, "{avant} -> {plein}");
        // La règle des tropiques ignore la pluie lue par le jeu : le matin reste sec.
        env.precipitation = true;
        env.heure = 10.0;
        let sec_malgre_le_jeu = ambiante(&env, &d, &meteo, &r());
        env.precipitation = false;
        assert_eq!(sec_malgre_le_jeu, ambiante(&env, &d, &meteo, &r()));
    }

    #[test]
    fn une_riviere_ou_une_plage_a_la_famille_des_terres_voisines() {
        // Retour en jeu du 16/12/2026 : une rivière qui traverse un village du désert. Poids du
        // lissage : le point 2, les quatre voisins à 32 blocs 1.
        use Famille::*;
        let desert = [(Ocean, 2.0), (Aride, 1.0), (Aride, 1.0), (Ocean, 1.0), (Temperee, 1.0)];
        assert_eq!(famille_du_lieu("minecraft:river", Ocean, &desert), Aride);
        assert_eq!(famille_du_lieu("minecraft:beach", Ocean, &desert), Aride);
        let jungle = [(Ocean, 2.0), (Tropicale, 1.0), (Tropicale, 1.0), (Ocean, 1.0), (Ocean, 1.0)];
        assert_eq!(famille_du_lieu("minecraft:river", Ocean, &jungle), Tropicale);
        // Sans terre autour, ou poids illisibles : la sienne.
        let eau = [(Ocean, 2.0), (Ocean, 1.0)];
        assert_eq!(famille_du_lieu("minecraft:river", Ocean, &eau), Ocean);
        assert_eq!(famille_des_terres(&eau), None);
        assert_eq!(famille_du_lieu("minecraft:river", Ocean, &[(Aride, f32::NAN), (Aride, -1.0)]), Ocean);
        // La mer garde sa famille, et une terre la sienne.
        assert_eq!(famille_du_lieu("minecraft:warm_ocean", Ocean, &desert), Ocean);
        assert_eq!(famille_du_lieu("minecraft:plains", Temperee, &desert), Temperee);
        // À poids égal, la première lue.
        let moitie = [(Temperee, 1.0), (Aride, 1.0)];
        assert_eq!(famille_du_lieu("minecraft:river", Ocean, &moitie), Temperee);
        // De bout en bout : la rivière du désert ne voit pas la pluie du jeu.
        let r = Reglages::default();
        let mut env = Environnement::du_biome_regle("minecraft:river", 1.5, 0.3, &r);
        env.famille = famille_du_lieu(&env.biome, env.famille, &desert);
        env.precipitation = true;
        let t = temps_du_lieu(&env, &date(45, 0.0, 28), &MeteoJour::default(), &r);
        assert_eq!((t.pluie, t.orage), (0.0, 0.0));
    }

    #[test]
    fn sur_une_riviere_du_desert_l_air_est_celui_du_desert() {
        // Décision de Kolann du 16/12/2026 (« air du désert ») : plus d'oasis. Rivière au point
        // (poids 2) et au nord, désert aux trois autres voisins ; difficulté normale (×1,2).
        let r = Reglages::default();
        assert_eq!(r.amplitudes_climat(), (1.2, 1.2));
        let lus = [
            ("minecraft:river", 0.5, 0.5, 2.0),
            ("minecraft:desert", 2.0, 0.0, 1.0),
            ("minecraft:desert", 2.0, 0.0, 1.0),
            ("minecraft:river", 0.5, 0.5, 1.0),
            ("minecraft:desert", 2.0, 0.0, 1.0),
        ];
        let t_voisins = (0.5 * 3.0 + 2.0 * 3.0) / 6.0;
        let riviere = profil_du_lieu(&lus, t_voisins, &r).unwrap();
        let desert = Profil::du_biome("minecraft:desert", 2.0, 0.0, t_voisins, &r);
        assert!((riviere.moyenne - desert.moyenne).abs() < 1e-4, "{riviere:?} / {desert:?}");
        assert!((riviere.amplitude - desert.amplitude).abs() < 1e-4);
        for i in 0..4 {
            assert!((riviere.saisons[i] - desert.saisons[i]).abs() < 1e-4);
        }
        let voisins: Vec<(Famille, f32)> = lus.iter().map(|&(b, tv, _, p)| (famille_du_biome(b, tv), p)).collect();
        let mut env = Environnement::du_biome_regle("minecraft:river", t_voisins, 0.25, &r);
        env.profil = riviere;
        env.famille = famille_du_lieu("minecraft:river", env.famille, &voisins);
        assert_eq!(env.famille, Famille::Aride);
        let mut sable = Environnement::du_biome_regle("minecraft:desert", 2.0, 0.0, &r);
        sable.profil = desert;
        let meteo = MeteoJour::default();
        // Aube du cœur de l'hiver (5 h) et après-midi du cœur de l'été (14 h), ciel clair.
        for (jour, heure, bas, haut) in [(98, 5.0, -5.5, -2.0), (42, 14.0, 47.5, 51.0)] {
            env.heure = heure;
            sable.heure = heure;
            let d = date(jour, (heure - 6.0).rem_euclid(24.0) / 24.0, 28);
            let (a, b) = (ambiante(&env, &d, &meteo, &r), ambiante(&sable, &d, &meteo, &r));
            assert!((a - b).abs() < 1e-3, "rivière {a} / désert {b}");
            assert!((bas..haut).contains(&a), "jour {jour} à {heure} h : {a}");
        }
        // Une mer garde son air ; une eau sans terre lue garde le sien.
        let seule = [("minecraft:river", 0.5, 0.5, 2.0), ("minecraft:river", 0.5, 0.5, 1.0)];
        let p = profil_du_lieu(&seule, 0.5, &r).unwrap();
        assert!((p.moyenne - Profil::du_biome("minecraft:river", 0.5, 0.5, 0.5, &r).moyenne).abs() < 1e-4);
        assert!(profil_du_lieu(&[], 0.5, &r).is_none());
    }

    #[test]
    fn entre_deux_terres_l_air_de_la_riviere_glisse_sans_saut() {
        // Une rivière entre une plaine et un désert : les voisins passent un à un de la plaine au
        // désert. L'air moyen monte à chaque pas, d'au plus un tiers de l'écart entre les deux.
        let r = Reglages::default();
        let plaine = Profil::du_biome("minecraft:plains", 0.8, 0.4, 0.8, &r).moyenne;
        let sable = Profil::du_biome("minecraft:desert", 2.0, 0.0, 2.0, &r).moyenne;
        let mut avant: Option<f32> = None;
        for n in 0..=3 {
            let mut lus = vec![("minecraft:river", 0.5, 0.5, 2.0), ("minecraft:river", 0.5, 0.5, 1.0)];
            for i in 0..3 {
                lus.push(if i < n { ("minecraft:desert", 2.0, 0.0, 1.0) } else { ("minecraft:plains", 0.8, 0.4, 1.0) });
            }
            let m = profil_du_lieu(&lus, 1.0, &r).unwrap().moyenne;
            if let Some(a) = avant {
                assert!(m > a && m - a <= (sable - plaine) / 3.0 + 1e-3, "pas {n} : {a} -> {m}");
            }
            avant = Some(m);
        }
    }

    #[test]
    fn les_vagues_comptent_pour_moitie_sous_les_tropiques() {
        let d = date(3, 0.0, 28);
        let calme = MeteoJour::default();
        let vague = MeteoJour { vague: 6.0, ..MeteoJour::default() };
        for (biome, t, h, part) in [("minecraft:jungle", 0.95, 0.9, 0.5), ("minecraft:plains", 0.8, 0.4, 1.0)] {
            let mut env = Environnement::du_biome(biome, t, h);
            env.heure = 10.0;
            let ecart = ambiante(&env, &d, &vague, &r()) - ambiante(&env, &d, &calme, &r());
            assert!((ecart - 6.0 * part).abs() < 1e-4, "{biome} : {ecart}");
        }
    }

    #[test]
    fn l_eau_liquide_ne_descend_pas_sous_zero() {
        assert_eq!(temperature_eau(-25.0), 0.0);
        assert_eq!(temperature_eau(12.0), 12.0);
    }
}