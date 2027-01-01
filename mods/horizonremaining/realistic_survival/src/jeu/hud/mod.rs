//! Le HUD de Realistic Survival tel que dessiné (`communication/outils/hud.py`, validé par Kolann) :
//! température à gauche de la barre d'objets, soif et maladie au-dessus de la faim, nutrition à
//! droite, médaillon de saison en haut à gauche, cartes de détail touche H tenue, et le carnet de
//! survie dans l'inventaire (`carnet`).
//!
//! - `glyphes` : les glyphes et couleurs, en données ;
//! - `places` : ce qui se décide sans dessiner (places, seuils, choix calme / panneau / danger) ;
//! - `textes` : ce que disent cartes et pages ;
//! - `dessin`, `elements` : le dessin.

pub mod carnet;
pub mod dessin;
pub mod elements;
pub mod glyphes;
pub mod places;
pub mod textes;

use std::sync::Mutex;

use mod_api::{ClientHost, DrawContext, Hand, KeyConflictContext, KeyRegistration, LivingRef};

use crate::jeu::etat::{self, MOD_ID, VueClient};
use places::{Cotes, Ecran};

/// La touche tenue pour les cartes de détail (H par défaut, Options > Commandes).
pub const TOUCHE_DETAIL: &str = "detail";
/// Sa touche par défaut.
pub const TOUCHE_DETAIL_DEFAUT: &str = "key.keyboard.h";

/// La touche des cartes de détail, inscrite au démarrage (`Hooks::register`).
pub fn touche_detail() -> KeyRegistration {
    let mut k = KeyRegistration::new(TOUCHE_DETAIL, TOUCHE_DETAIL_DEFAUT).context(KeyConflictContext::InGame);
    k.label = "key.realistic_survival.detail".into();
    k
}

/// L'horloge du HUD : les ticks client, pour le clignotement et le tremblement.
pub mod horloge {
    use std::sync::atomic::{AtomicU64, Ordering};

    static TICKS: AtomicU64 = AtomicU64::new(0);

    pub fn avancer() -> u64 {
        TICKS.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Le cadre de danger grave se montre une demi-seconde sur deux.
    pub fn clignote_visible() -> bool {
        (TICKS.load(Ordering::Relaxed) / 10).is_multiple_of(2)
    }

    /// Le tremblement des gouttes change de sens tous les deux ticks.
    pub fn secousse() -> u8 {
        ((TICKS.load(Ordering::Relaxed) / 2) % 2) as u8
    }
}

static SUIVI: Mutex<places::Suivi> = Mutex::new(places::Suivi::new());

/// Chaque tick client, après la copie de l'état : une mesure du corps par seconde.
pub fn tick(v: &VueClient) {
    if horloge::avancer().is_multiple_of(20) && v.pret {
        etat::verrou(&SUIVI).mesurer(v.etat.t_corps);
    }
}

/// Le client quitte le monde.
pub fn oublier() {
    *etat::verrou(&SUIVI) = places::Suivi::new();
    carnet::oublier();
    crate::jeu::fraicheur::oublier_client();
}

pub(crate) use crate::jeu::client::jour_client;

/// Ce que le joueur voit du ciel à cet instant : `None` dans le Nether, l'End ou sous terre ; sinon
/// le ciel du calendrier, nuit et neige comprises (`places::ciel_vu`).
pub fn ciel_du_moment(v: &VueClient, day_time: i64) -> Option<places::CielVu> {
    if !places::ciel_visible(v.famille, v.sous_terre) {
        return None;
    }
    let heure = crate::domaine::ambiance::ticks_vers_heure(day_time);
    // Pluie ou neige d'après l'air du mod chez le joueur, pas d'après le biome (C1 du lot « sol »).
    Some(places::ciel_vu(v.etat.meteo().ciel, places::nuit(heure), crate::domaine::climat::neige_ici(true, v.etat.t_amb)))
}

/// La mesure de la police du jeu, pour couper les textes.
pub fn mesureur(draw: &dyn DrawContext) -> impl Fn(&str, bool) -> f32 + '_ {
    move |t, gras| dessin::largeur(draw, t, gras)
}

/// Les rangées de cœurs de la monture vivante du joueur (0 à pied ou en bateau).
fn rangs_monture(host: &dyn ClientHost, entite: mod_api::EntityRef) -> u32 {
    let vie = entite.vehicle(host).and_then(|m| LivingRef::new(m).max_health(host));
    places::rangs_monture(vie)
}

/// Dessine le HUD dans la couche du mod.
pub fn dessiner(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let [gw, gh] = draw.size();
    carnet::retenir_largeur(gw);
    let v = etat::vue_client();
    if !v.pret {
        return;
    }
    // F1 cache l'interface : le HUD aussi (G-E1).
    if host.hud_mode() != mod_api::HudMode::AllVisible {
        return;
    }
    let Some(joueur) = host.local_player() else {
        return;
    };
    if joueur.is_creative(host).unwrap_or(false) || joueur.is_spectator(host).unwrap_or(false) {
        return;
    }
    let r = etat::reglages();
    let e = &v.etat;
    // Les textes dans la langue du joueur, refaits quand elle change (revue E12).
    let l = crate::jeu::langue::client(host);
    let ecran = Ecran::new(gw, gh);
    let options = host.gui_options();
    let entite = joueur.entity();
    let cotes = Cotes {
        main_gauche: options.main_hand_left,
        main_secondaire: LivingRef::new(entite).hand_item(host, Hand::Off).is_some(),
        indicateur_barre: options.attack_indicator == 2,
    };
    let (decal_temp, decal_nutri) = places::decalages(cotes);
    let sous_l_eau = entite.is_under_water(host).unwrap_or(false)
        || matches!((entite.air_supply(host), entite.max_air_supply(host)), (Some(a), Some(m)) if a < m);
    let detail = host.is_down(MOD_ID, TOUCHE_DETAIL);
    let tendance = etat::verrou(&SUIVI).tendance();
    let etat_corps = e.etat_corps(&r);
    let danger = places::danger(etat_corps);
    let bas_cartes = gh - 64.0;
    // Les cartes du bas (température, soif, nutrition), rangées ensemble à la fin.
    let mut cartes: Vec<elements::CarteMise> = Vec::new();
    let mut places_cartes: Vec<[f32; 4]> = Vec::new();

    if r.modules.temperature {
        let causes = places::causes(e);
        let t = elements::Thermique {
            corps: e.t_corps,
            causes: &causes,
            danger,
            tendance,
            cadre_visible: !places::grave(etat_corps) || horloge::clignote_visible(),
            zone_saine: places::zone_saine(&r, e.graisses_basses(&r)),
        };
        let x = places::borne_x(ecran.hb_x - 5.0 - decal_temp - elements::THERMIQUE_L, elements::THERMIQUE_L, gw);
        if detail {
            let c = elements::mettre_carte(
                &textes::carte_temperature(e, &r, danger, tendance, &l),
                places::CARTE_TEMPERATURE_L,
                &mesureur(draw),
            );
            places_cartes.push([x + elements::THERMIQUE_L - c.w, bas_cartes - c.h, c.w, c.h]);
            cartes.push(c);
        }
        elements::thermique(draw, &t, x, gh, &l);
    }
    if r.modules.hydratation {
        let y = places::y_soif(&ecran, sous_l_eau, rangs_monture(host, entite));
        let stade = places::stade_germe(e.maladie.stade());
        elements::soif(draw, &ecran, y, e.soif.niveau, stade, horloge::secousse());
        if detail {
            let c = elements::mettre_carte(&textes::carte_soif(e, &r, &l), places::CARTE_SOIF_L, &mesureur(draw));
            places_cartes.push([ecran.hb_x + places::BARRE_L - c.w, bas_cartes - c.h, c.w, c.h]);
            cartes.push(c);
        }
    }
    if r.modules.nutrition {
        let x = places::borne_x(ecran.hb_x + places::BARRE_L + 5.0 + decal_nutri, elements::NUTRITION_L, gw);
        elements::nutrition(draw, e.nutrition.jauges, x, ecran.hb_y);
        if detail {
            let c = elements::mettre_carte(&textes::carte_nutrition(e, &l), places::CARTE_NUTRITION_L, &mesureur(draw));
            places_cartes.push([x, bas_cartes - c.h, c.w, c.h]);
            cartes.push(c);
        }
    }
    places::ranger_cartes(&mut places_cartes, gw);
    for (c, p) in cartes.iter().zip(&places_cartes) {
        elements::carte(draw, c, p[0], p[1]);
    }
    // L'écran F3 prend le coin du haut à gauche (G-E1).
    if r.modules.saisons && host.native_corner_shown(mod_api::Corner::TopLeft) {
        let day_time = jour_client(host);
        let d = crate::jeu::client::date_client(&v, day_time);
        let ciel = ciel_du_moment(&v, day_time);
        let (x, y) = (4.0, 4.0);
        elements::medaillon(draw, d.saison.index(), d.jour_saison, d.jours_par_saison, ciel.map(|c| c.glyphe()), x, y);
        if detail {
            let c = elements::mettre_carte(&textes::carte_saison(e, &d, ciel, &l), places::CARTE_SAISON_L, &mesureur(draw));
            let cx = places::borne_x(x + 21.0, c.w, gw);
            // Son bord bas sous le médaillon, comme la maquette ; une carte plus haute descend.
            elements::carte(draw, &c, cx, (y + 46.0 - c.h).max(2.0));
        } else {
            elements::lignes_medaillon(draw, &textes::lignes_medaillon(e, &d, ciel.is_some(), &l), x, y);
        }
    }
}
