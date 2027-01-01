//! Jour des saisons, côté serveur : l'horloge de l'Overworld avance à la vitesse que donne le
//! domaine (`domaine::jour::CielDuJour::vitesse`), par la commande du jeu `/time rate`.
//!
//! Pourquoi cette voie (ARCHITECTURE.md, ADR 0006) : tout ce que le jeu fait selon l'heure (lumière
//! du ciel, apparition et brûlure des monstres, abeilles, fermiers, lits, fleurs-œil, grinceur,
//! sièges des villages) lit l'horloge par ses timelines. En faisant durer les 12 000 tics du jour
//! du jeu la vraie durée du jour, tout suit sans rien réécrire, `day_time`, `/time set`, les
//! marqueurs (`/time set noon`) et le réveil au lit (`wake_up_from_sleep`, 0 = lever réel) gardent
//! leur sens, et les clients reçoivent la vitesse avec l'horloge (pas de saut d'image).
//!
//! Discrétion et sûreté (D7 de la revue) :
//! - la commande passe par `Commands::run_command`, sans sortie : rien n'est annoncé aux
//!   opérateurs, aucune règle de jeu n'est touchée ;
//! - la vitesse est reposée toutes les 10 s sans condition, et entre deux dès qu'elle s'écarte de
//!   0,3 % de la dernière posée (`a_poser`) ;
//! - la vitesse réelle se mesure par l'avance de `day_time` ; si un autre (commande, autre mod) l'a
//!   changée, le journal le dit une fois et `/survie jour` aussi ;
//! - un refus ne compte pas la vitesse comme posée : l'essai suivant attend de plus en plus ;
//! - une marque dans les données du monde (`etat::HORLOGE`) dit que le mod y a posé une vitesse :
//!   module coupé ou à l'arrêt, le mod ne remet 1 que si elle existe.

use std::sync::Mutex;

use mod_api::{Holder, LevelRef, PlayerRef, ServerHost, Text};

use crate::domaine::jour::{CielDuJour, ReglageJour};

use crate::jeu::etat::{self, HORLOGE, Horloge};
use crate::jeu::serveur::{self, journal};

/// Tics entre deux examens de la vitesse (une seconde).
const PERIODE: i64 = 20;
/// Tics après lesquels la vitesse est reposée sans condition (10 s).
const RAFRAICHIR: i64 = 200;
/// Écart relatif à la dernière vitesse posée au-delà duquel on la repose avant les 10 s.
const SEUIL: f32 = 0.003;
/// Écart relatif entre la vitesse mesurée et la vitesse posée qui signale un tiers.
const ECART_TIERS: f32 = 0.05;
/// Tics de mesure au moins, pour que l'arrondi de l'horloge (± 1 tic) pèse moins de 1 %.
const MESURE_MIN: i64 = 100;

/// Ce que le mod sait de l'horloge de ce monde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EtatHorloge {
    /// Dernière vitesse posée et acceptée ; `None` : à poser.
    pub posee: Option<f32>,
    /// `game_time` et `day_time` à cette pose (départ de la mesure).
    depuis: (i64, i64),
    /// Refus de suite, et pas d'essai avant ce `game_time`.
    refus: u32,
    essai_suivant: i64,
    /// Vitesse mesurée qui ne suit pas la vitesse posée (un tiers l'a changée), confirmée par deux
    /// mesures de suite.
    pub tiers: Option<f32>,
    doute: bool,
    tiers_ecrit: bool,
    /// La marque du monde, lue au premier examen : `None` pas encore lue.
    marque: Option<bool>,
}

impl EtatHorloge {
    const NEUF: EtatHorloge = EtatHorloge {
        posee: None,
        depuis: (0, 0),
        refus: 0,
        essai_suivant: i64::MIN,
        tiers: None,
        doute: false,
        tiers_ecrit: false,
        marque: None,
    };
}

static HORLOGE_DU_MOD: Mutex<EtatHorloge> = Mutex::new(EtatHorloge::NEUF);

fn horloge() -> std::sync::MutexGuard<'static, EtatHorloge> {
    HORLOGE_DU_MOD.lock().unwrap_or_else(|e| {
        HORLOGE_DU_MOD.clear_poison();
        e.into_inner()
    })
}

/// Le monde est fermé : l'horloge du mod repart à neuf, même si `server_stopping` n'est pas passé
/// (contre-revue passe 5, JOUR-M2).
pub fn oublier_le_monde() {
    *horloge() = EtatHorloge::NEUF;
}

/// Faut-il poser `voulue`, la dernière vitesse posée étant `posee`, il y a `depuis` tics ? Oui si
/// rien n'est posé, toutes les 10 s, ou si l'écart relatif passe 0,3 %.
pub fn a_poser(posee: Option<f32>, voulue: f32, depuis: i64) -> bool {
    match posee {
        None => true,
        Some(p) if !p.is_finite() || p <= 0.0 => true,
        Some(p) => depuis >= RAFRAICHIR || ((voulue - p) / p).abs() >= SEUIL,
    }
}

/// Vitesse mesurée entre deux relevés (`game_time`, `day_time`) ; `None` si la mesure est trop
/// courte ou si l'horloge a sauté (lit, `/time set`) ou ne bouge pas (`advance_time` coupée).
pub fn vitesse_mesuree(avant: (i64, i64), apres: (i64, i64)) -> Option<f32> {
    let tics = apres.0.saturating_sub(avant.0);
    if tics < MESURE_MIN {
        return None;
    }
    let v = apres.1.saturating_sub(avant.1) as f32 / tics as f32;
    (v > 0.01 && v < 10.0).then_some(v)
}

/// La mesure dit-elle qu'un autre a changé la vitesse posée ?
pub fn changee_par_un_tiers(posee: f32, mesuree: f32) -> bool {
    posee > 0.0 && ((mesuree - posee) / posee).abs() > ECART_TIERS
}

/// Attente avant l'essai suivant, après `refus` refus de suite : 2, 4, 8… secondes, 256 au plus.
pub fn attente_apres_refus(refus: u32) -> i64 {
    PERIODE * (1i64 << refus.clamp(1, 8))
}

/// Chaque tic du niveau principal, après la lecture de l'heure (`serveur::tick_niveau`).
pub fn tic(host: &mut dyn ServerHost, level: LevelRef) {
    if host.level(crate::jeu::lecture::OVERWORLD) != Some(level) {
        return;
    }
    let m = etat::monde();
    if !m.pret || m.game_time % PERIODE != 0 {
        return;
    }
    let mut h = *horloge();
    if h.marque.is_none() {
        h.marque = Some(serveur::lire(host, &HORLOGE, Holder::Level).is_some_and(|x| x.posee_par_le_mod));
    }
    if !m.reglage_ciel.actif {
        // Module coupé : la vitesse du jeu, seulement si le mod en avait posé une autre.
        if h.marque == Some(true) && m.game_time >= h.essai_suivant {
            remettre(host, &mut h, m.game_time);
        }
        *horloge() = h;
        return;
    }
    let voulue = (m.ciel.vitesse(m.day_time) * 1000.0).round() / 1000.0;
    let depuis = m.game_time.saturating_sub(h.depuis.0);
    if voulue.is_finite() && voulue > 0.0 && a_poser(h.posee, voulue, depuis) && m.game_time >= h.essai_suivant {
        mesurer(&mut h, (m.game_time, m.day_time));
        if lancer(host, &commande(voulue)) {
            if h.posee.is_none() {
                if h.marque != Some(true) {
                    serveur::ecrire(host, &HORLOGE, Holder::Level, Horloge { posee_par_le_mod: true });
                    h.marque = Some(true);
                }
                journal(&format!("jour des saisons : horloge du monde réglée par le mod (× {voulue:.3})"));
            }
            h.posee = Some(voulue);
            h.depuis = (m.game_time, m.day_time);
            h.refus = 0;
        } else {
            refuser(&mut h, m.game_time, voulue);
        }
    }
    *horloge() = h;
}

/// Mesure la vitesse depuis la dernière pose, juste avant d'en poser une autre.
fn mesurer(h: &mut EtatHorloge, maintenant: (i64, i64)) {
    let (Some(posee), Some(mesuree)) = (h.posee, vitesse_mesuree(h.depuis, maintenant)) else {
        return;
    };
    if !changee_par_un_tiers(posee, mesuree) {
        h.doute = false;
        h.tiers = None;
        return;
    }
    if !h.doute {
        h.doute = true;
        return;
    }
    h.tiers = Some(mesuree);
    if !h.tiers_ecrit {
        h.tiers_ecrit = true;
        journal(&format!(
            "jour des saisons : l'horloge avance à × {mesuree:.3} au lieu de × {posee:.3} ; un autre (commande \
             /time rate, autre mod) la change : le mod la repose toutes les 10 s"
        ));
    }
}

fn refuser(h: &mut EtatHorloge, game_time: i64, voulue: f32) {
    h.refus = h.refus.saturating_add(1);
    let attente = attente_apres_refus(h.refus);
    h.essai_suivant = game_time.saturating_add(attente);
    if h.refus == 1 {
        journal(&format!(
            "jour des saisons : « {} » refusée ; nouvel essai dans {} s, puis de plus en plus espacés",
            commande(voulue),
            attente / 20
        ));
    }
}

/// Remet la vitesse du jeu et efface la marque.
fn remettre(host: &mut dyn ServerHost, h: &mut EtatHorloge, game_time: i64) {
    if lancer(host, &commande(1.0)) {
        serveur::ecrire(host, &HORLOGE, Holder::Level, Horloge { posee_par_le_mod: false });
        h.marque = Some(false);
        h.posee = None;
        h.refus = 0;
        journal("jour des saisons : horloge du monde remise à la vitesse du jeu (× 1)");
    } else {
        refuser(h, game_time, 1.0);
    }
}

/// Lance `ligne` comme la console, sans rien en annoncer aux opérateurs (`run_command` n'a pas de
/// sortie). Rend `true` si elle a tourné sans échouer.
fn lancer(host: &mut dyn ServerHost, ligne: &str) -> bool {
    host.commands().run_command(ligne)
}

/// La commande du jeu qui règle la vitesse de l'horloge de la dimension principale.
fn commande(vitesse: f32) -> String {
    format!("time rate {vitesse:.3}")
}

/// À l'arrêt du serveur : si le mod a posé une vitesse dans ce monde, l'horloge repart à la vitesse
/// du jeu dans la sauvegarde, pour qu'un monde ouvert sans le mod ne garde pas une vitesse figée.
/// La marque reste : le mod reposera sa vitesse au prochain lancement.
pub fn arret(host: &mut dyn ServerHost) {
    let h = *horloge();
    if h.marque == Some(true) && h.posee.is_some_and(|v| (v - 1.0).abs() >= 0.0005) {
        if lancer(host, &commande(1.0)) {
            journal("jour des saisons : horloge remise à × 1 pour la sauvegarde");
        } else {
            journal("jour des saisons : la remise de l'horloge à × 1 a échoué ; /time rate 1 la remet");
        }
    }
    *horloge() = EtatHorloge::NEUF;
}

/// L'état de l'horloge, pour `/survie jour`.
pub fn etat_horloge() -> EtatHorloge {
    *horloge()
}

/// Une heure d'horloge traduite : « 7 h 41 » en français, « 7:41 » en anglais.
pub fn heure_texte_traduit(h: f32) -> Text {
    let (h, m) = crate::domaine::jour::heure_lisible(h);
    crate::jeu::eau::message("heure_horloge", vec![Text::literal(h.to_string()), Text::literal(format!("{m:02}"))])
}

/// Une durée en heures et minutes traduite : « 15 h 22 » en français, « 15h 22m » en anglais.
pub fn duree_texte_traduit(h: f32) -> Text {
    let (h, m) = crate::domaine::jour::heure_lisible(h);
    crate::jeu::eau::message("duree_hm", vec![Text::literal(h.to_string()), Text::literal(format!("{m:02}"))])
}

/// La ligne du réveil, dans la barre d'action (E2) : « 15 h 22 de sommeil, réveil au lever
/// (7 h 41) ». `heures` : le temps vraiment dormi, d'après l'horloge réelle du saut, et non plus la
/// nuit entière (contre-revue passe 5, JOUR-m3 : un somme d'orage ou un coucher tardif ne dit plus
/// « nuit de 15 h ») ; `matin` : le ciel du jour du réveil.
pub fn ligne_du_reveil(heures: f32, matin: &CielDuJour) -> Text {
    let heures = if heures.is_finite() { heures.max(0.0) } else { 0.0 };
    crate::jeu::eau::message("jour_reveil", vec![duree_texte_traduit(heures), heure_texte_traduit(matin.lever())])
}

/// Nuit à partir de laquelle le mod prévient, une fois, que les nuits sont longues (E2).
const NUIT_LONGUE: f32 = 14.0;

/// Le conseil des longues nuits est-il à donner maintenant (au coucher d'une nuit longue) ?
pub fn conseil_nuit_a_donner(ciel: &CielDuJour, actif: bool, day_time: i64, deja: bool) -> bool {
    let p = day_time.rem_euclid(24_000);
    actif && !deja && ciel.duree_nuit() >= NUIT_LONGUE && (12_000..14_000).contains(&p)
}

/// Chaque seconde d'un joueur de l'Overworld : le conseil des longues nuits, une fois (E2). Rend
/// `true` s'il est parti (l'état du joueur est à écrire).
pub fn conseiller_la_nuit(host: &mut dyn ServerHost, player: PlayerRef, e: &mut etat::EtatJoueur) -> bool {
    let m = etat::monde();
    if !conseil_nuit_a_donner(&m.ciel, m.reglage_ciel.actif, m.day_time, e.conseil_nuit) {
        return false;
    }
    let mut args = vec![duree_texte_traduit(m.ciel.duree_nuit()), heure_texte_traduit(m.ciel_a(m.day_time.saturating_add(24_000)).lever())];
    // Et le froid attendu à l'aube, au lieu du joueur (revue E5).
    let cle = match crate::jeu::serveur::aubes_du_joueur(player.uuid()) {
        Some(a) if a.cette_nuit.is_finite() => {
            args.push(crate::jeu::format::nombre_texte(a.cette_nuit, 0));
            "jour_conseil_nuit_froid"
        }
        _ => "jour_conseil_nuit",
    };
    if player.tell(host, crate::jeu::eau::message(cle, args)) != Ok(true) {
        return false;
    }
    e.conseil_nuit = true;
    true
}

/// Les lignes de `/survie jour` : clés de traduction et valeurs traduites (E12, E13).
/// `horloge` : pour les opérateurs, l'état de l'horloge du mod.
pub fn lignes_du_jour(ciel: &CielDuJour, demain: &CielDuJour, day_time: i64, reglage: &ReglageJour, horloge: Option<&EtatHorloge>) -> Vec<(&'static str, Vec<Text>)> {
    let mut l = vec![("jour_heure", vec![heure_texte_traduit(ciel.heure_horloge(day_time))])];
    if !reglage.actif {
        l.push(("jour_coupe", vec![]));
    } else {
        l.push(("jour_soleil", vec![heure_texte_traduit(ciel.lever()), heure_texte_traduit(ciel.coucher()), duree_texte_traduit(ciel.duree())]));
        l.push(("jour_midi", vec![crate::jeu::format::nombre_texte(ciel.hauteur_a_midi(), 0)]));
        l.push(("jour_nuit", vec![duree_texte_traduit(ciel.duree_nuit()), heure_texte_traduit(demain.lever())]));
        if reglage.amplitude < 0.995 {
            l.push(("jour_amplitude", vec![crate::jeu::format::nombre_texte(reglage.amplitude * 100.0, 0)]));
        }
    }
    if let Some(h) = horloge {
        match h.posee {
            Some(v) if reglage.actif => l.push(("jour_horloge", vec![crate::jeu::format::nombre_texte(v, 3)])),
            _ if reglage.actif => l.push(("jour_horloge_attente", vec![])),
            _ => {}
        }
        l.push(("jour_repere", vec![]));
        if let Some(t) = h.tiers {
            l.push(("jour_tiers", vec![crate::jeu::format::nombre_texte(t, 3)]));
        }
    }
    l
}

/// Les mêmes, en textes traduits.
pub fn textes_du_jour(operateur: bool) -> Vec<Text> {
    let m = etat::monde();
    let h = etat_horloge();
    let demain = m.ciel_a(m.day_time.saturating_add(24_000));
    lignes_du_jour(&m.ciel, &demain, m.day_time, &m.reglage_ciel, operateur.then_some(&h))
        .into_iter()
        .map(|(cle, args)| crate::jeu::eau::message(cle, args))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_commande_s_ecrit_avec_un_point() {
        assert_eq!(commande(0.6549), "time rate 0.655");
        assert_eq!(commande(1.0), "time rate 1.000");
    }

    #[test]
    fn la_vitesse_se_repose_toutes_les_dix_secondes_ou_au_dela_du_seuil() {
        assert!(a_poser(None, 1.0, 0));
        assert!(a_poser(Some(f32::NAN), 1.0, 0));
        assert!(!a_poser(Some(0.700), 0.701, 20), "0,14 % : on attend");
        assert!(a_poser(Some(0.700), 0.703, 20), "0,43 % : on repose");
        assert!(a_poser(Some(0.700), 0.697, 20));
        assert!(a_poser(Some(0.700), 0.700, RAFRAICHIR), "10 s : sans condition");
        assert!(!a_poser(Some(0.700), 0.700, RAFRAICHIR - 20));
    }

    #[test]
    fn la_mesure_dit_un_tiers_et_ignore_les_sauts() {
        // 200 tics à × 0,7 : 140 tics d'horloge.
        assert_eq!(vitesse_mesuree((0, 0), (200, 140)), Some(0.7));
        assert_eq!(vitesse_mesuree((0, 0), (40, 28)), None, "trop court");
        assert_eq!(vitesse_mesuree((0, 0), (200, 9_000)), None, "lit ou /time set");
        assert_eq!(vitesse_mesuree((0, 5), (200, 5)), None, "advance_time coupée");
        assert_eq!(vitesse_mesuree((0, 5_000), (200, 100)), None, "l'horloge a reculé");
        assert!(!changee_par_un_tiers(0.7, 0.705));
        assert!(changee_par_un_tiers(0.7, 1.0));
        assert!(changee_par_un_tiers(0.7, 0.5));
    }

    #[test]
    fn apres_un_refus_l_attente_double() {
        assert_eq!(attente_apres_refus(1), 40);
        assert_eq!(attente_apres_refus(2), 80);
        assert_eq!(attente_apres_refus(8), 20 * 256);
        assert_eq!(attente_apres_refus(50), 20 * 256);
        let mut h = EtatHorloge::NEUF;
        refuser(&mut h, 1_000, 0.7);
        assert_eq!((h.posee, h.essai_suivant), (None, 1_040), "un refus ne compte pas la vitesse posée");
        refuser(&mut h, 1_040, 0.7);
        assert_eq!(h.essai_suivant, 1_120);
    }

    #[test]
    fn le_conseil_des_longues_nuits_part_une_fois_au_coucher_d_hiver() {
        let r = ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };
        let (hiver, ete) = (CielDuJour::du_jour(98, &r), CielDuJour::du_jour(42, &r));
        assert!(conseil_nuit_a_donner(&hiver, true, 98 * 24_000 + 12_500, false));
        assert!(!conseil_nuit_a_donner(&hiver, true, 98 * 24_000 + 12_500, true), "une fois");
        assert!(!conseil_nuit_a_donner(&hiver, true, 98 * 24_000 + 6_000, false), "au coucher");
        assert!(!conseil_nuit_a_donner(&ete, true, 42 * 24_000 + 12_500, false), "nuit courte");
        assert!(!conseil_nuit_a_donner(&hiver, false, 98 * 24_000 + 12_500, false), "module coupé");
    }

    #[test]
    fn le_reveil_dit_la_nuit_et_l_heure_du_lever() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let r = ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };
        let hiver = CielDuJour::du_jour(98, &r);
        let t = ligne_du_reveil(hiver.duree_nuit(), &hiver);
        assert!(rendre(&t, &fr).contains("15\u{a0}h\u{a0}22") && rendre(&t, &fr).contains("7\u{a0}h\u{a0}41"));
        assert!(rendre(&t, &en).contains("15h\u{a0}22m") && rendre(&t, &en).contains("7:41"));
        // Contre-revue passe 5, JOUR-m3 : un somme de trois heures dit trois heures.
        assert!(rendre(&ligne_du_reveil(3.0, &hiver), &fr).contains("3\u{a0}h\u{a0}00"));
        assert!(rendre(&ligne_du_reveil(f32::NAN, &hiver), &en).contains("0h\u{a0}00m"));
    }

    #[test]
    fn survie_jour_dit_le_soleil_la_nuit_et_pour_l_operateur_l_horloge() {
        use crate::jeu::langue::essais::{rendre, table};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let r = ReglageJour { actif: true, amplitude: 1.0, jours_par_saison: 28 };
        let hiver = CielDuJour::du_jour(98, &r);
        let cles = |l: Vec<(&'static str, Vec<Text>)>| l.into_iter().map(|(c, _)| c).collect::<Vec<_>>();
        let joueur = lignes_du_jour(&hiver, &hiver, 98 * 24_000 + 6_000, &r, None);
        assert_eq!(cles(joueur.clone()), vec!["jour_heure", "jour_soleil", "jour_midi", "jour_nuit"]);
        assert_eq!(rendre(&joueur[0].1[0], &fr), "12\u{a0}h\u{a0}00");
        assert_eq!(rendre(&joueur[0].1[0], &en), "12:00");
        assert_eq!(rendre(&joueur[1].1[0], &fr), "7\u{a0}h\u{a0}41");
        assert_eq!(rendre(&joueur[1].1[0], &en), "7:41");
        assert_eq!(rendre(&joueur[2].1[0], &en), "21");
        let h = EtatHorloge { posee: Some(0.671), tiers: Some(1.0), ..EtatHorloge::NEUF };
        let op_lignes = lignes_du_jour(&hiver, &hiver, 0, &ReglageJour { amplitude: 0.5, ..r }, Some(&h));
        let op = cles(op_lignes.clone());
        assert!(op.contains(&"jour_amplitude") && op.contains(&"jour_horloge") && op.contains(&"jour_repere") && op.contains(&"jour_tiers"));
        let horloge = op_lignes.iter().find(|(c, _)| *c == "jour_horloge").unwrap();
        assert_eq!(rendre(&horloge.1[0], &en), "0.671");
        let coupe = cles(lignes_du_jour(&CielDuJour::du_jeu(), &CielDuJour::du_jeu(), 0, &ReglageJour::DU_JEU, None));
        assert_eq!(coupe, vec!["jour_heure", "jour_coupe"]);
    }

    #[test]
    fn un_tiers_se_confirme_par_deux_mesures() {
        let mut h = EtatHorloge { posee: Some(0.7), depuis: (0, 0), ..EtatHorloge::NEUF };
        mesurer(&mut h, (200, 200));
        assert_eq!(h.tiers, None, "une mesure peut venir d'un saut");
        h.depuis = (200, 200);
        mesurer(&mut h, (400, 400));
        assert_eq!(h.tiers, Some(1.0));
        h.depuis = (400, 400);
        mesurer(&mut h, (600, 540));
        assert_eq!(h.tiers, None);
    }
}
