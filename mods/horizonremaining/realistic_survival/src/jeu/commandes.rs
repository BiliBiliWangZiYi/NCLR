//! La commande `/survie` : lire l'état, la saison, la météo ; fixer la date ou l'état (opérateurs).

use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, CommandSource, Flow, Holder, PermissionLevel,
    PlayerRef, ServerHost, Text,
};

use crate::domaine::climat::DetailRessenti;
use crate::domaine::corps::EtatCorps;
use crate::domaine::maladie::{Maladie, Stade};
use crate::domaine::meteo;
use crate::domaine::reglages::{Difficulte, ModeleHabitat};
use crate::domaine::saisons::date;
use crate::jeu::etat::{self, JOUEUR};
use crate::jeu::eau::message;
use crate::jeu::{format, langue, serveur};

pub fn enregistrer(commandes: &mut Vec<Command>) {
    commandes.push(Command::new("survie"));
    commandes.push(Command::new("survie etat"));
    commandes.push(Command::new("survie saison"));
    commandes.push(Command::new("survie meteo"));
    commandes.push(Command::new("survie chaleur"));
    commandes.push(Command::new("survie elevage"));
    commandes.push(Command::new("survie sol"));
    commandes.push(Command::new("survie jour"));
    commandes.push(Command::new("survie musique"));
    commandes.push(Command::op("survie saison fixer <jour:integer>", 2));
    commandes.push(Command::op("survie corps <temperature:number>", 2));
    commandes.push(Command::op("survie soif <niveau:integer>", 2));
    commandes.push(Command::op("survie maladie <gravite:integer>", 2));
    commandes.push(Command::op("survie tempete <kmh:integer>", 2));
}

/// Les branches d'opérateur revérifient le niveau : la commande enregistrée l'exige déjà, mais un autre
/// mod pourrait enregistrer une usage « survie … » plus permissive (les arbres se fusionnent).
fn est_operateur(source: &CommandSource) -> bool {
    // Liste blanche : une variante ajoutée plus tard à l'énumération ne donne pas le droit (G-C5).
    source.permission().level() >= PermissionLevel::Gamemasters.level()
}

fn qui(source: &CommandSource) -> String {
    match source {
        CommandSource::Player { player, .. } => format!("joueur {:032x}", player.uuid()),
        CommandSource::Console { .. } => "console".into(),
        _ => "bloc de commande ou fonction".into(),
    }
}

/// Une réponse de la commande, traduite par le jeu du joueur (revue E12).
fn dire_texte(host: &mut dyn ServerHost, ligne: Text) {
    let _ = host.commands().feedback(ligne);
}

/// Un nombre entier dans un message.
fn entier(v: impl ToString) -> Text {
    Text::literal(v.to_string())
}

/// Le texte vide, à la place d'une partie facultative d'un message.
fn rien() -> Text {
    Text::literal("")
}

/// Une phrase suivie, s'il y a lieu, d'une seconde.
fn suivi_de(t: Text, suite: Option<Text>) -> Text {
    match suite {
        Some(s) => t.append(Text::literal(" ")).append(s),
        None => t,
    }
}

pub fn executer(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    commande: &CommandInvocation,
) -> Flow {
    let mots: Vec<&str> = commande.literals.iter().map(String::as_str).collect();
    if mots.first() != Some(&"survie") {
        return Flow::Continue;
    }
    let joueur = match source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    };
    let en_jeu = || message("cmd_en_jeu", vec![]);
    let pas_charge = || message("cmd_pas_charge", vec![]);
    match mots.as_slice() {
        ["survie"] | ["survie", "etat"] => match joueur {
            Some(p) => etat_joueur(host, p.uuid(), est_operateur(source)),
            None => dire_texte(host, en_jeu()),
        },
        ["survie", "saison"] => saison(host),
        ["survie", "jour"] => {
            for ligne in crate::jeu::jour::textes_du_jour(est_operateur(source)) {
                let _ = host.commands().feedback(ligne);
            }
        }
        ["survie", "musique"] => {
            for ligne in crate::jeu::musique::lignes_debug(
                joueur.map(|p| p.uuid()),
                est_operateur(source),
            ) {
                dire_texte(host, ligne);
            }
        }
        ["survie", "elevage"] => dire_texte(host, serveur::bilan_elevage()),
        ["survie", "meteo"] => {
            // La tempête du jour suit le bulletin du jour, avant la mesure au lieu (revue E1, E17).
            let tempete = joueur.and_then(|p| crate::jeu::vent::ligne_tempete(host, p));
            meteo_du_jour(host, joueur.map(|p| p.uuid()), tempete);
            // Le vent chez le joueur (lot « vent ») : fort, d'ouest, en rafales.
            if let Some(texte) = joueur.and_then(|p| crate::jeu::vent::ligne_meteo(host, p)) {
                let _ = host.commands().feedback(texte);
            }
        }
        // Le joueur d'abord (E11) ; les mesures pour les opérateurs ; la console n'a pas de sol (S10).
        ["survie", "sol"] => match joueur {
            Some(p) => {
                for ligne in crate::jeu::sol::pour_le_joueur(host, p) {
                    let _ = host.commands().feedback(ligne);
                }
                if est_operateur(source) {
                    let _ = host.commands().feedback(crate::jeu::sol::bilan());
                }
            }
            None => dire_texte(host, en_jeu()),
        },
        ["survie", "chaleur"] => match joueur {
            Some(p) => chaleur(host, p, est_operateur(source)),
            None => dire_texte(host, en_jeu()),
        },
        ["survie", "saison", "fixer"]
        | ["survie", "corps"]
        | ["survie", "soif"]
        | ["survie", "maladie"]
        | ["survie", "tempete"]
            if !est_operateur(source) =>
        {
            dire_texte(host, message("cmd_operateur", vec![]))
        }
        // Une tempête de vent pour les essais (lot « vent ») : 10 minutes, partout ; 0 l'arrête.
        ["survie", "tempete"] => match commande.argument("kmh") {
            // Avant le premier tic du monde principal, l'horloge du mod est à 0 : la fin de la
            // tempête serait fausse, elle s'éteindrait au premier tic (revue C3).
            Some(CommandArgumentValue::Integer(k)) if *k > 0 && etat::game_time() == 0 => {
                dire_texte(host, message("cmd_tempete_pas_pret", vec![]))
            }
            Some(CommandArgumentValue::Integer(k)) if *k >= 0 => {
                let (avant, kmh) = crate::jeu::vent::forcer(*k as f32);
                // Au journal seulement quand la tempête change : un bloc de commande en
                // répétition ne le noie pas (revue C2).
                if avant != (kmh > 0.0).then_some(kmh) {
                    serveur::journal(&if kmh > 0.0 {
                        format!("tempête de vent d'essai à {kmh:.0}\u{a0}km/h, déclenchée par {}", qui(source))
                    } else {
                        format!("tempête de vent d'essai arrêtée par {}", qui(source))
                    });
                }
                let r = etat::reglages();
                // Une valeur ramenée à 200 km/h, un arrêt sans tempête en cours : dits (revue E16).
                let plafond = if *k as f32 > kmh && kmh > 0.0 {
                    message("cmd_tempete_plafond", vec![])
                } else {
                    rien()
                };
                // Deux lignes courtes plutôt qu'un pavé de cinq lignes dans la discussion (revue E15) :
                // ce qui est déclenché, puis où elle pousse.
                let mut lignes = Vec::new();
                if kmh > 0.0 {
                    let kmh_txt = format::nombre_texte(kmh, 0);
                    let moitie = format::nombre_texte(kmh / 2.0, 0);
                    let suite = if kmh < crate::domaine::vent::SEUIL_KMH {
                        message("cmd_tempete_sans_poussee", vec![])
                    } else if kmh >= crate::domaine::vent::BLESSE_DES_KMH {
                        message("cmd_tempete_blesse", vec![])
                    } else {
                        rien()
                    };
                    lignes.push(message("cmd_tempete_lancee", vec![kmh_txt.clone(), plafond]));
                    lignes.push(message("cmd_tempete_detail", vec![kmh_txt, moitie, suite]));
                } else if avant.is_some() {
                    lignes.push(message("cmd_tempete_arretee", vec![]));
                } else {
                    lignes.push(message("cmd_tempete_aucune", vec![]));
                }
                if !r.vent_souffle() {
                    lignes.push(message("cmd_tempete_vent_coupe", vec![]));
                }
                for l in lignes {
                    dire_texte(host, l);
                }
            }
            _ => dire_texte(host, message("cmd_tempete_usage", vec![])),
        },
        ["survie", "saison", "fixer"] => match commande.argument("jour") {
            Some(CommandArgumentValue::Integer(j)) if *j >= 1 => {
                let demande = *j as i64;
                let r = etat::reglages();
                let sans_saisons = || (!r.modules.saisons).then(|| message("cmd_fixer_sans_saisons", vec![]));
                match serveur::fixer_jour(host, demande - 1) {
                    Some((ancien, fixe)) => {
                        let jour = fixe + 1;
                        serveur::journal(&format!(
                            "calendrier fixé au jour {jour} (il était au jour {}) par {}",
                            ancien + 1,
                            qui(source)
                        ));
                        let d = date(fixe, 0.0, r.jours_par_saison);
                        let borne = if jour != demande {
                            message("cmd_fixer_borne", vec![entier(demande), entier(etat::MAX_JOURS + 1)])
                        } else {
                            rien()
                        };
                        let fait = message(
                            "cmd_fixer_fait",
                            vec![entier(jour), borne, message(&langue::cle_date(&d), vec![])],
                        );
                        dire_texte(host, suivi_de(fait, sans_saisons()));
                    }
                    None => {
                        let deja = message("cmd_fixer_deja", vec![entier(demande.min(etat::MAX_JOURS + 1))]);
                        dire_texte(host, suivi_de(deja, sans_saisons()));
                    }
                }
            }
            Some(_) => dire_texte(host, message("cmd_fixer_invalide", vec![])),
            None => dire_texte(host, message("cmd_fixer_sans_jour", vec![])),
        },
        ["survie", "corps"] => match (joueur, commande.argument("temperature")) {
            (None, _) => dire_texte(host, en_jeu()),
            (Some(p), Some(CommandArgumentValue::Number(t))) => {
                let demande = *t as f32;
                let applique = if demande.is_finite() {
                    demande.clamp(20.0, 45.0)
                } else {
                    37.0
                };
                if let Some(change) = modifier(host, p.uuid(), |e| e.t_corps = applique) {
                    noter(change, &format!(
                        "température du corps fixée à {applique:.1} °C par {}",
                        qui(source)
                    ));
                    let borne = if applique != demande {
                        message("cmd_corps_borne", vec![format::nombre_texte(demande, 1)])
                    } else {
                        rien()
                    };
                    dire_texte(host, message("cmd_corps_fait", vec![format::nombre_texte(applique, 1), borne]));
                } else {
                    dire_texte(host, pas_charge());
                }
            }
            (Some(_), _) => dire_texte(host, message("cmd_corps_sans", vec![])),
        },
        ["survie", "soif"] => match (joueur, commande.argument("niveau")) {
            (None, _) => dire_texte(host, en_jeu()),
            (Some(p), Some(CommandArgumentValue::Integer(n))) => {
                let applique = (*n).clamp(0, 20);
                // La réserve ne dépasse pas la jauge fixée (G-E6).
                let fixer_eau = |e: &mut etat::EtatJoueur| {
                    e.soif.niveau = applique as f32;
                    e.soif.reserve = e.soif.reserve.min(applique as f32);
                };
                if let Some(change) = modifier(host, p.uuid(), fixer_eau) {
                    noter(change, &format!(
                        "eau fixée à {applique} sur 20 par {}",
                        qui(source)
                    ));
                    let borne = if applique != *n { message("cmd_soif_borne", vec![entier(n)]) } else { rien() };
                    dire_texte(host, message("cmd_soif_fait", vec![entier(applique), borne]));
                } else {
                    dire_texte(host, pas_charge());
                }
            }
            (Some(_), _) => dire_texte(host, message("cmd_soif_sans", vec![])),
        },
        ["survie", "maladie"] => match (joueur, commande.argument("gravite")) {
            (None, _) => dire_texte(host, en_jeu()),
            (Some(p), Some(CommandArgumentValue::Integer(n))) => {
                let r = etat::reglages();
                let plafond = Maladie::plafond(r.difficulte == Difficulte::Accessible) as i32;
                let applique = (*n).clamp(0, plafond);
                let avant = serveur::lire(host, &JOUEUR, Holder::Player(p.uuid()))
                    .map(|e| e.maladie.gravite)
                    .unwrap_or(0.0);
                // Sans incubation : les symptômes du stade viennent tout de suite.
                let fixer = |e: &mut etat::EtatJoueur| {
                    e.maladie = Maladie {
                        gravite: applique as f32,
                        calme: e.maladie.calme,
                        apaise: e.maladie.apaise,
                        ..Maladie::default()
                    }
                };
                if let Some(change) = modifier(host, p.uuid(), fixer) {
                    let stade = Maladie {
                        gravite: applique as f32,
                        ..Maladie::default()
                    }
                    .stade();
                    noter(change, &format!(
                        "gravité de la maladie fixée à {applique} (elle était à {avant:.0}) par {}",
                        qui(source)
                    ));
                    dire_texte(host, ligne_maladie_fixee(*n, applique, plafond, stade, r.modules.hydratation));
                } else {
                    dire_texte(host, pas_charge());
                }
            }
            (Some(_), _) => dire_texte(host, message("cmd_maladie_sans", vec![])),
        },
        _ => return Flow::Continue,
    }
    Flow::Cancel
}

/// « Gravité de la maladie fixée à 30 (gastro (2/4)). », la borne quand la demande la dépasse, et le
/// rappel quand le module hydratation est coupé.
fn ligne_maladie_fixee<N: PartialEq + ToString + Copy>(demande: N, applique: N, plafond: i32, stade: Stade, hydratation: bool) -> Text {
    let borne = if applique != demande {
        message("cmd_maladie_borne", vec![entier(demande), entier(plafond)])
    } else {
        rien()
    };
    let fait = message(
        "cmd_maladie_fait",
        vec![entier(applique), message(langue::cle_stade(stade), vec![]), borne],
    );
    suivi_de(fait, (!hydratation).then(|| message("cmd_maladie_coupe", vec![])))
}

/// `/survie chaleur` : la pièce où l'on se tient, ce qui la chauffe, et pour un opérateur ce que coûte
/// la simulation (ADR 0005), traduits dans la langue du client.
fn chaleur(host: &mut dyn ServerHost, joueur: PlayerRef, operateur: bool) {
    let r = etat::reglages();
    if !r.modules.habitat || !r.modules.temperature {
        dire_texte(host, message("cmd_chaleur_coupee", vec![]));
    } else if r.modele_habitat == ModeleHabitat::Simple {
        let ici = match serveur::lire(host, &JOUEUR, Holder::Player(joueur.uuid())) {
            Some(e) if e.abri && e.t_interieur.is_finite() => {
                Some(message("cmd_chaleur_piece", vec![format::nombre_texte(e.t_interieur, 0)]))
            }
            Some(_) => Some(message("cmd_chaleur_pas_piece", vec![])),
            None => None,
        };
        if let Some(ici) = ici {
            dire_texte(host, ici);
        }
        dire_texte(host, message("cmd_chaleur_simple", vec![]));
    } else if joueur.is_spectator(host).unwrap_or(false) {
        dire_texte(host, message("cmd_chaleur_spectateur", vec![]));
    } else {
        match crate::jeu::thermique::resume(joueur.uuid(), operateur) {
            Some(lignes) => {
                for ligne in lignes {
                    dire_texte(host, ligne);
                }
            }
            None => dire_texte(host, message("cmd_chaleur_pas_lue", vec![])),
        }
    }
}

/// Change l'état d'un joueur : `None` s'il n'est pas chargé, sinon s'il a changé. Une commande qui
/// ne change rien (bloc de commande répétitif) n'écrit pas au journal (G-C8).
fn modifier(host: &mut dyn ServerHost, uuid: u128, f: impl FnOnce(&mut etat::EtatJoueur)) -> Option<bool> {
    let mut e = serveur::lire(host, &JOUEUR, Holder::Player(uuid))?;
    let avant = e.clone();
    f(&mut e);
    let change = e != avant;
    JOUEUR.set(host.attachments(), Holder::Player(uuid), e).ok()?;
    Some(change)
}

/// Journalise le geste d'un opérateur seulement s'il a changé quelque chose.
fn noter(change: bool, texte: &str) {
    if change {
        serveur::journal(texte);
    }
}

/// « Corps 35,2 °C (frissons, fièvre) · ressenti 2 °C · air 3 °C · à l'abri (18 °C dedans) ».
fn ligne_du_corps(e: &etat::EtatJoueur, r: &crate::domaine::reglages::Reglages) -> Text {
    let etat_corps = e.etat_corps(r);
    let abri = if e.abri && e.t_interieur.is_finite() {
        message("cmd_etat_abri", vec![format::nombre_texte(e.t_interieur, 0)])
    } else {
        rien()
    };
    let mut mots: Vec<Text> = Vec::new();
    if etat_corps != EtatCorps::Normal {
        mots.push(message(langue::cle_corps(etat_corps), vec![]));
    }
    if r.modules.hydratation
        && let Some(f) = langue::cle_fievre(e.t_corps, e.maladie.symptomes(0).fievre)
    {
        mots.push(message(f, vec![]));
    }
    let corps = if mots.is_empty() {
        rien()
    } else {
        Text::literal(" (").append(format::joindre(mots, ", ")).append(Text::literal(")"))
    };
    message(
        if e.abri { "cmd_etat_corps_dehors" } else { "cmd_etat_corps" },
        vec![
            format::nombre_texte(e.t_corps, 1),
            corps,
            format::nombre_texte(e.t_res, 0),
            format::nombre_texte(e.t_amb, 0),
            abri,
        ],
    )
}

/// « habitué au froid (35 %) » : l'acclimatation du joueur, traduite dans la langue du client.
fn acclimatation(a: f32) -> Text {
    let pourcent = (a.abs() * 100.0).round();
    if pourcent < 5.0 {
        message("acclim_aucune", vec![])
    } else {
        let cle = if a < 0.0 { "acclim_froid" } else { "acclim_chaud" };
        message(cle, vec![format::nombre_texte(pourcent, 0)])
    }
}

/// « Eau 9 sur 20 · mouillé 40 % · pas acclimaté · malade : gastro (2/4) », la gravité et
/// l'incubation pour un opérateur.
fn ligne_de_l_eau(e: &etat::EtatJoueur, operateur: bool) -> Text {
    let mut ligne = message(
        "cmd_etat_eau",
        vec![
            entier(crate::domaine::hydratation::points(e.soif.niveau)),
            format::nombre_texte(e.mouillure * 100.0, 0),
            acclimatation(e.acclimatation),
        ],
    );
    let stade = e.maladie.stade();
    if stade > Stade::Incubation {
        ligne = ligne.append(message("cmd_etat_malade", vec![message(langue::cle_stade(stade), vec![])]));
    }
    // La gravité et l'incubation restent cachées au joueur : l'opérateur les voit pour régler.
    if operateur && e.maladie.gravite > 0.0 {
        ligne = ligne.append(message("cmd_etat_gravite", vec![format::nombre_texte(e.maladie.gravite, 0)]));
        if e.maladie.incubation > 0.0 {
            ligne = ligne.append(message("cmd_etat_incubation", vec![format::nombre_texte(e.maladie.incubation, 0)]));
        }
    }
    ligne
}

/// « Nutrition (sur 100) : glucides 55, protéines 12 (manque), … · bien nourri ».
fn ligne_de_la_nutrition(n: &crate::domaine::nutrition::Nutrition) -> Text {
    let jauges: Vec<Text> = langue::CLES_GROUPES
        .iter()
        .zip(n.jauges.iter())
        .map(|(g, v)| {
            let nom = message(g, vec![]);
            if *v <= 0.0 {
                message("cmd_nutri_epuise", vec![nom])
            } else if *v < 20.0 {
                message("cmd_nutri_manque", vec![nom, format::nombre_texte(*v, 0)])
            } else {
                message("cmd_nutri_jauge", vec![nom, format::nombre_texte(*v, 0)])
            }
        })
        .collect();
    let bien = if crate::domaine::nutrition::bien_nourri(n) { message("cmd_etat_bien_nourri", vec![]) } else { rien() };
    message("cmd_etat_nutrition", vec![format::joindre(jauges, ", "), bien])
}

fn etat_joueur(host: &mut dyn ServerHost, uuid: u128, operateur: bool) {
    let r = etat::reglages();
    let Some(e) = serveur::lire(host, &JOUEUR, Holder::Player(uuid)) else {
        dire_texte(host, message("cmd_etat_pas_charge", vec![]));
        return;
    };
    // En créatif ou en spectateur, la survie est en pause : les chiffres sont figés (G-E2).
    if let Some(p) = host.player(uuid)
        && (p.is_creative(host).unwrap_or(false) || p.is_spectator(host).unwrap_or(false))
    {
        dire_texte(host, message("cmd_etat_pause", vec![]));
    }
    if !r.modules.temperature {
        dire_texte(host, message("cmd_etat_temperature_coupee", vec![]));
    } else {
        dire_texte(host, ligne_du_corps(&e, &r));
        let t_air = if e.abri && e.t_interieur.is_finite() { e.t_interieur } else { e.t_amb };
        if let Some(pourquoi) = pourquoi_ce_ressenti(&etat::memoire(uuid).ressenti, e.abri, t_air) {
            dire_texte(host, pourquoi);
        }
        // Ce que comptent les vêtements portés, doublures et enduit compris, et la zone de confort
        // habillée (lot A2).
        if let Some(p) = host.player(uuid) {
            let ligne = crate::jeu::vetements::ligne_survie(host, p, e.t_amb, e.t_res, e.acclimatation, e.mouillure);
            dire_texte(host, ligne);
        }
    }
    if !r.modules.hydratation {
        dire_texte(host, message("cmd_etat_hydratation_coupee", vec![]));
    } else {
        dire_texte(host, ligne_de_l_eau(&e, operateur));
    }
    dire_texte(host, crate::jeu::air::ligne_survie(uuid));
    if !r.modules.nutrition {
        dire_texte(host, message("cmd_etat_nutrition_coupee", vec![]));
    } else {
        dire_texte(host, ligne_de_la_nutrition(&e.nutrition));
    }
    if let Some(ligne) = crate::jeu::musique::ligne_etat_court(uuid) {
        dire_texte(host, ligne);
    }
}

/// « Ressenti : air 5 · vent -5 · habits trempés -6 », ou rien quand rien ne s'écarte de l'air
/// d'un degré ou plus.
/// `t_air` : l'air de la pièce quand on est à l'abri, l'air du dehors sinon ; un départ qui s'en
/// écarte est celui de l'eau où l'on se tient.
pub fn pourquoi_ce_ressenti(d: &DetailRessenti, abri: bool, t_air: f32) -> Option<Text> {
    let depart = if d.dans_eau || (d.depart - t_air).abs() > 0.1 {
        "ressenti_eau"
    } else if abri {
        "ressenti_piece"
    } else {
        "ressenti_air"
    };
    let mut postes = vec![message(depart, vec![format::nombre_texte(d.depart, 0)])];
    for (cle, v) in [
        // Un vent qui réchauffe (au-delà de 37 °C) se dit brûlant : « vent +4 » surprendrait.
        (if d.vent > 0.0 { "ressenti_vent_chaud" } else { "ressenti_vent" }, d.vent),
        ("ressenti_moite", d.lourdeur),
        ("ressenti_soleil", d.soleil),
        ("ressenti_trempe", d.mouillure),
        ("ressenti_sources", d.sources),
    ] {
        if v.abs() >= 1.0 {
            let signe = Text::literal(if v > 0.0 { "+" } else { "" });
            postes.push(message(cle, vec![signe.append(format::nombre_texte(v, 0))]));
        }
    }
    // Dans l'eau, le départ seul s'explique : c'est l'eau qui donne le ressenti (G-E3).
    (d.dans_eau || postes.len() > 1).then(|| message("ressenti_detail", vec![format::joindre(postes, " · ")]))
}

fn saison(host: &mut dyn ServerHost) {
    let (d, _, _) = serveur::date_du_jour();
    let r = etat::reglages();
    let _ = host.commands().feedback(ligne_de_la_saison(&d, r.modules.saisons));
    for ligne in crate::jeu::jour::textes_du_jour(false) {
        let _ = host.commands().feedback(ligne);
    }
    // Les écarts du climat de la partie et leur origine (lot « amplitudes », revue E6).
    let _ = host.commands().feedback(ligne_du_climat(&r));
}

/// « Jour 85 : début de l'hiver, jour 1 sur 28 de la saison, année 1. », traduit (revue E12) ; saisons
/// coupées, le rappel qu'il fait toujours fin de printemps.
fn ligne_de_la_saison(d: &crate::domaine::saisons::Date, saisons: bool) -> Text {
    let n = |v: i64| Text::literal(v.to_string());
    let ligne = message(
        "saison_du_jour",
        vec![
            n(d.jour + 1),
            message(&langue::cle_date(d), vec![]),
            n(i64::from(d.jour_saison) + 1),
            n(i64::from(d.jours_par_saison)),
            n(d.annee + 1),
        ],
    );
    if saisons {
        ligne
    } else {
        ligne.append(Text::literal(" ")).append(message("saisons_coupees_rappel", vec![]))
    }
}

/// Un coefficient du climat, en texte : « 1,2 ». Pour le journal du serveur, en français ; un message
/// au joueur passe par `format::nombre_texte`.
pub(crate) fn fois(k: f32) -> String {
    format::decimal(k, 1).replace('.', ",")
}

/// La clé de l'origine des coefficients du climat : la difficulté, ou un réglage du serveur.
pub(crate) fn origine_du_climat(r: &crate::domaine::reglages::Reglages) -> &'static str {
    match r.origine_climat() {
        Some(Difficulte::Accessible) => "climat_origine_accessible",
        Some(Difficulte::Moderee) => "climat_origine_moderee",
        Some(Difficulte::Exigeante) => "climat_origine_exigeante",
        None => "climat_origine_reglage",
    }
}

/// « Climat de la partie : écarts ×1,2 (difficulté modérée). » ; en anglais « ×1.2 » (revue E12).
fn ligne_du_climat(r: &crate::domaine::reglages::Reglages) -> Text {
    let (saisons, jour) = r.amplitudes_climat();
    let origine = message(origine_du_climat(r), vec![]);
    if saisons == jour {
        message("climat_partie", vec![format::nombre_texte(saisons, 1), origine])
    } else {
        message(
            "climat_partie_deux",
            vec![format::nombre_texte(saisons, 1), format::nombre_texte(jour, 1), origine],
        )
    }
}

fn meteo_du_jour(host: &mut dyn ServerHost, joueur: Option<u128>, tempete: Option<Text>) {
    if !etat::reglages().modules.meteo {
        let _ = host.commands().feedback(message("meteo_coupee", vec![]));
        return;
    }
    let (d, m, demain) = serveur::date_du_jour();
    let r = etat::reglages();
    // Sous les tropiques, la pluie suit l'horloge et non la météo du jour (`meteo::temps_ici`) : ni
    // ciel tiré ni baromètre, mais l'averse, la mousson et le vent (revue E3, E4, E12).
    let tropiques = joueur
        .and_then(|u| serveur::lire(host, &JOUEUR, Holder::Player(u)))
        .is_some_and(|e| e.tropiques & etat::TROPIQUES_ACTIFS != 0);
    if tropiques {
        meteo_des_tropiques(host, &d, &m, &r);
        if let Some(t) = tempete {
            let _ = host.commands().feedback(t);
        }
        if let Some((t, precipitation, neige)) = joueur.and_then(crate::jeu::sol::air_du_joueur) {
            let _ = host.commands().feedback(ici_maintenant(t, precipitation, neige, 0));
        }
        return;
    }
    let _ = host.commands().feedback(ligne_du_temps(&m, &demain, tempete.is_some()));
    // La tempête du jour suit le bulletin, avant la mesure au lieu (lot « vent », revue E1, E17).
    if let Some(t) = tempete {
        let _ = host.commands().feedback(t);
    }
    // Ce qui tombe chez le joueur, d'après l'air du mod (`climat::neige_ici`, C1) et la pluie du lieu.
    if let Some((t, precipitation, neige)) = joueur.and_then(crate::jeu::sol::air_du_joueur) {
        let _ = host.commands().feedback(ici_maintenant(t, precipitation, neige, 0));
    }
    // Le plus froid de la nuit qui vient, dehors au lieu du joueur (revue E5).
    if let Some(a) = joueur.and_then(serveur::aubes_du_joueur) {
        let _ = host.commands().feedback(cette_nuit(a.cette_nuit));
    }
}

/// « Aujourd'hui : beau temps, vent moyen 12 km/h, vague de froid : 8 °C sous la normale. Demain :
/// orage (baromètre 3/15, tempête). Une vague de chaleur arrive demain. », traduit (revue E12).
fn ligne_du_temps(m: &meteo::MeteoJour, demain: &meteo::MeteoJour, tempete: bool) -> Text {
    // Une vague est un écart à la normale, pas une température (revue E6).
    let vague = if m.vague > 0.0 {
        message("meteo_vague_chaleur", vec![format::nombre_texte(m.vague, 0)])
    } else if m.vague < 0.0 {
        message("meteo_vague_froid", vec![format::nombre_texte(-m.vague, 0)])
    } else {
        Text::literal("")
    };
    // Le vent moyen ne compte pas la tempête du jour : dit, pour ne pas contredire sa ligne (lot
    // « vent », revue E1).
    let vague = if tempete { message("meteo_hors_tempete", vec![vague]) } else { vague };
    let annonce = if !m.vague_demain {
        Text::literal("")
    } else if demain.vague < 0.0 {
        message("meteo_vague_froid_demain", vec![])
    } else {
        message("meteo_vague_chaleur_demain", vec![])
    };
    message(
        "meteo_du_jour",
        vec![
            message(langue::cle_ciel(m.ciel), vec![]),
            format::nombre_texte(m.vent_moyen, 0),
            vague,
            message(langue::cle_ciel(demain.ciel), vec![]),
            format::barometre(meteo::barometre(demain)),
            annonce,
        ],
    )
}

/// « Cette nuit : jusqu'à -6 °C. » : le plus froid de la nuit qui vient (`serveur::aubes_du_joueur`).
fn cette_nuit(t: f32) -> Text {
    message("meteo_cette_nuit", vec![format::nombre_texte(t, 0)])
}

/// `/survie meteo` sous les tropiques : le vent et la vague du jour (comptée pour moitié, `climat::
/// PART_VAGUE_TROPIQUES`), l'averse ou la mousson, et les éclairs quand le reste du monde est sous
/// l'orage (le jeu n'a qu'une météo : sa foudre tombe aussi ici).
fn meteo_des_tropiques(host: &mut dyn ServerHost, d: &crate::domaine::saisons::Date, m: &meteo::MeteoJour, r: &crate::domaine::reglages::Reglages) {
    let message = |cle: &str, args: Vec<String>| crate::jeu::eau::message(cle, args.into_iter().map(Text::literal).collect());
    let vent = format::decimal(m.vent_moyen, 0);
    let vague = m.vague * crate::domaine::climat::PART_VAGUE_TROPIQUES;
    let ligne = if vague > 0.0 {
        message("tropiques_vent_chaleur", vec![vent, format::decimal(vague, 0)])
    } else if vague < 0.0 {
        message("tropiques_vent_froid", vec![vent, format::decimal(-vague, 0)])
    } else {
        message("tropiques_vent", vec![vent])
    };
    let _ = host.commands().feedback(ligne);
    let demain = crate::domaine::saisons::date_effective(d.jour.saturating_add(1), 0.0, d.jours_par_saison, r.modules.saisons);
    for (cle, args) in meteo::annonce_tropicale(d, &demain, r.modules.saisons) {
        let _ = host.commands().feedback(message(cle, args));
    }
    if m.ciel == meteo::Ciel::Orage {
        let _ = host.commands().feedback(message("tropiques_eclairs", vec![]));
    }
}

/// « Ici : air à -2 °C ; il neige. » : ce qui tombe chez le joueur et l'air qui en décide, avec les
/// mots de `/survie sol` (revue E12).
/// `chiffres` : décimales de l'air (0 pour `/survie meteo`, 1 pour `/survie sol`).
pub(crate) fn ici_maintenant(t: f32, precipitation: bool, neige: bool, chiffres: usize) -> Text {
    let tombe = if neige {
        "sol_tombe_neige"
    } else if precipitation {
        "sol_tombe_pluie"
    } else {
        "sol_tombe_rien"
    };
    message("sol_ici", vec![format::nombre_texte(t, chiffres), message(tombe, vec![])])
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::jeu::langue::essais::{rendre, table};

    #[test]
    fn la_meteo_dit_ce_qui_tombe_ici_d_apres_l_air_du_mod() {
        let (fr, en) = (table("fr_fr"), table("en_us"));
        assert_eq!(rendre(&ici_maintenant(-2.0, true, true, 0), &fr), "Ici\u{a0}: air à -2\u{a0}°C\u{a0}; il neige.");
        assert_eq!(rendre(&ici_maintenant(4.0, true, false, 0), &fr), "Ici\u{a0}: air à 4\u{a0}°C\u{a0}; il pleut.");
        assert_eq!(rendre(&ici_maintenant(12.0, false, false, 0), &en), "Here: air at 12\u{a0}°C; nothing is falling.");
        assert_eq!(rendre(&cette_nuit(-6.4), &fr), "Cette nuit\u{a0}: jusqu'à -6\u{a0}°C.");
        assert_eq!(rendre(&cette_nuit(-6.4), &en), "Tonight: down to -6\u{a0}°C.");
    }

    #[test]
    fn la_meteo_du_jour_se_lit_dans_la_langue_du_joueur() {
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let froid = meteo::MeteoJour {
            ciel: meteo::Ciel::Anticyclone,
            vent_moyen: 12.3,
            vague: -8.0,
            vague_demain: false,
            ..Default::default()
        };
        let demain = meteo::MeteoJour { ciel: meteo::Ciel::Orage, vague: -8.0, ..Default::default() };
        let b = meteo::barometre(&demain);
        let barometre = rendre(&format::barometre(b), &fr);
        assert_eq!(
            rendre(&ligne_du_temps(&froid, &demain, false), &fr),
            format!(
                "Aujourd'hui\u{a0}: beau temps, vent moyen 12\u{a0}km/h, vague de froid\u{a0}: 8\u{a0}°C sous la normale. \
                 Demain\u{a0}: orage (baromètre {barometre})."
            )
        );
        let chaud = meteo::MeteoJour { vague: 5.0, vague_demain: true, ..froid };
        let canicule = meteo::MeteoJour { vague: 5.0, ..demain };
        let anglais = rendre(&ligne_du_temps(&chaud, &canicule, false), &en);
        assert!(anglais.starts_with("Today: fair weather, average wind 12\u{a0}km/h, heat wave: 5\u{a0}°C above normal."), "{anglais}");
        assert!(anglais.ends_with(" A heat wave arrives tomorrow."), "{anglais}");
        assert!(anglais.contains("Tomorrow: thunderstorm (barometer "), "{anglais}");
    }

    #[test]
    fn la_saison_se_lit_dans_la_langue_du_joueur() {
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let d = crate::domaine::saisons::date(28 * 3, 0.5, 28);
        assert_eq!(
            rendre(&ligne_de_la_saison(&d, true), &fr),
            "Jour 85\u{a0}: début de l'hiver, jour 1 sur 28 de la saison, année 1."
        );
        assert_eq!(rendre(&ligne_de_la_saison(&d, true), &en), "Day 85: early winter, day 1 of 28 in the season, year 1.");
        assert_eq!(
            rendre(&ligne_de_la_saison(&d, false), &en),
            "Day 85: early winter, day 1 of 28 in the season, year 1. Seasons are off: it is always late spring."
        );
        // Chaque date a son libellé, le même qu'au journal du serveur (`Date::libelle`).
        for jour in 0..28 * 4 {
            let d = crate::domaine::saisons::date(jour, 0.5, 28);
            assert_eq!(rendre(&message(&langue::cle_date(&d), vec![]), &fr), d.libelle(), "{jour}");
        }
    }

    #[test]
    fn le_climat_s_ecrit_avec_le_point_en_anglais() {
        use crate::domaine::reglages::{Difficulte, Reglages};
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let r = Reglages { difficulte: Difficulte::Exigeante, ..Reglages::default() };
        let (saisons, _) = r.amplitudes_climat();
        let anglais = rendre(&ligne_du_climat(&r), &en);
        let francais = rendre(&ligne_du_climat(&r), &fr);
        assert!(anglais.contains("hard difficulty"), "{anglais}");
        assert!(!anglais.contains("swings"), "{anglais}");
        assert!(anglais.contains(&format::decimal(saisons, 1).replace(',', ".")), "{anglais}");
        // Aucune virgule décimale en anglais.
        let c: Vec<char> = anglais.chars().collect();
        assert!(!c.windows(3).any(|w| w[0].is_ascii_digit() && w[1] == ',' && w[2].is_ascii_digit()), "{anglais}");
        assert!(francais.contains(&format!("×{}", format::decimal(saisons, 1))), "{francais}");
        // Le journal du serveur reste en français.
        assert_eq!(fois(1.2), "1,2");
    }

    #[test]
    fn les_branches_de_survie_se_lisent_dans_la_langue_du_joueur() {
        let (fr, en) = (table("fr_fr"), table("en_us"));
        // État du joueur : corps, eau, nutrition.
        let mut e = etat::EtatJoueur { t_corps: 35.2, t_res: 1.5, t_amb: 3.0, mouillure: 0.4, acclimatation: -0.35, ..Default::default() };
        e.soif.niveau = 8.2;
        e.maladie = Maladie { gravite: 40.0, ..Maladie::default() };
        e.nutrition.jauges = [55.0, 12.0, 0.0, 70.0];
        let r = crate::domaine::reglages::Reglages::default();
        let corps = rendre(&ligne_du_corps(&e, &r), &en);
        assert!(corps.starts_with("Body 35.2\u{a0}°C (shivering"), "{corps}");
        assert!(corps.ends_with("feels like 2\u{a0}°C · air 3\u{a0}°C"), "{corps}");
        let corps_fr = rendre(&ligne_du_corps(&e, &r), &fr);
        assert!(corps_fr.starts_with("Corps 35,2\u{a0}°C (frissons"), "{corps_fr}");
        let abri = etat::EtatJoueur { abri: true, t_interieur: 18.0, ..e.clone() };
        let abri = rendre(&ligne_du_corps(&abri, &r), &en);
        assert!(abri.ends_with("outside 3\u{a0}°C · sheltered (18\u{a0}°C inside)"), "{abri}");
        let eau = rendre(&ligne_de_l_eau(&e, true), &en);
        let stade = rendre(&message(langue::cle_stade(e.maladie.stade()), vec![]), &en);
        assert_eq!(
            eau,
            format!("Water 9 out of 20 · wet 40% · used to the cold (35%) · sick: {stade} · severity 40 out of 100")
        );
        let eau = rendre(&ligne_de_l_eau(&e, false), &fr);
        assert!(eau.starts_with("Eau 9 sur 20 · mouillé 40\u{a0}% · habitué au froid (35\u{a0}%)"), "{eau}");
        assert_eq!(rendre(&acclimatation(0.01), &en), "not acclimatized");
        let nutri = rendre(&ligne_de_la_nutrition(&e.nutrition), &en);
        assert_eq!(nutri, "Nutrition (out of 100): carbohydrates 55, proteins 12 (lacking), vegetables 0 (depleted), fats 70");
        let nutri = rendre(&ligne_de_la_nutrition(&e.nutrition), &fr);
        assert_eq!(nutri, "Nutrition (sur 100)\u{a0}: glucides 55, protéines 12 (manque), végétaux 0 (épuisé), graisses 70");
        // /survie maladie : la borne, le stade traduit, le module coupé.
        let fixe = rendre(&ligne_maladie_fixee(120, 100, 100, Stade::Epuisement, false), &en);
        assert_eq!(
            fixe,
            "Sickness severity set to 100 (exhaustion (4/4)) (requested: 120; severity goes from 0 to 100 at this difficulty). \
             The hydration module is off: no effect."
        );
        let fixe = rendre(&ligne_maladie_fixee(30, 30, 100, Stade::Gastro, true), &fr);
        assert_eq!(fixe, "Gravité de la maladie fixée à 30 (gastro (2/4)).");
    }

    #[test]
    fn chaque_cle_de_survie_existe_dans_les_deux_langues() {
        // Les clés passées en clair à `message` dans ce fichier.
        let code = include_str!("commandes.rs");
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        for langue in ["fr_fr", "en_us"] {
            let t = table(langue);
            let mut vues = 0;
            for morceau in code.split("message(\"").skip(1) {
                let cle = morceau.split('"').next().unwrap_or_default();
                assert!(t.contains_key(&format!("{}{cle}", langue::PREFIXE)), "{langue} : {cle}");
                vues += 1;
            }
            assert!(vues > 40, "{vues}");
        }
    }

    #[test]
    fn dans_l_eau_le_ressenti_s_explique_meme_sans_autre_poste() {
        // Eau à 12 °C quand l'air est à 12 °C : le départ est l'eau, et la ligne s'affiche (G-E3).
        let d = DetailRessenti { depart: 12.0, dans_eau: true, ..Default::default() };
        let (fr, en) = (table("fr_fr"), table("en_us"));
        let ligne = pourquoi_ce_ressenti(&d, false, 12.0).map(|t| rendre(&t, &fr));
        assert_eq!(ligne.as_deref(), Some("Ressenti\u{a0}: eau 12"));
        let air = DetailRessenti { depart: 12.0, ..Default::default() };
        assert!(pourquoi_ce_ressenti(&air, false, 12.0).is_none());
        // Les postes, signés, dans la langue du joueur.
        let vent = DetailRessenti { depart: 5.0, vent: -5.0, mouillure: -6.0, soleil: 2.4, ..Default::default() };
        let t = pourquoi_ce_ressenti(&vent, false, 5.0).unwrap();
        assert_eq!(rendre(&t, &fr), "Ressenti\u{a0}: air 5 · vent -5 · soleil +2 · habits trempés -6");
        assert_eq!(rendre(&t, &en), "Feels like: air 5 · wind -5 · sun +2 · soaked clothes -6");        // Au-delà de 37 °C, le vent réchauffe : il se dit brûlant.
        let chaud = DetailRessenti { depart: 45.0, vent: 4.0, ..Default::default() };
        let t = pourquoi_ce_ressenti(&chaud, false, 45.0).unwrap();
        assert_eq!(rendre(&t, &fr), "Ressenti\u{a0}: air 45 · vent brûlant +4");
        assert_eq!(rendre(&t, &en), "Feels like: air 45 · hot wind +4");
    }

    #[test]
    fn toutes_les_autres_sorties_survie_et_messages_sont_traduits() {
        let (fr, en, fr_ca) = (table("fr_fr"), table("en_us"), table("fr_ca"));
        assert_eq!(fr_ca, fr, "fr_ca.json doit suivre fr_fr.json (F-M2)");
        // Élevage (/survie elevage) et air (/survie).
        let elevage = serveur::bilan_elevage();
        assert!(rendre(&elevage, &fr).starts_with("Élevage\u{a0}:"));
        assert!(rendre(&elevage, &en).starts_with("Husbandry:"));
        let air = crate::jeu::air::ligne_survie(0xDEAD_BEEF_1234_5678);
        assert!(rendre(&air, &fr).starts_with("Air\u{a0}:") || rendre(&air, &fr).starts_with("Module air"));
        assert!(rendre(&air, &en).starts_with("Air:") || rendre(&air, &en).starts_with("Air module"));
        // Balayage exhaustif de toutes les clés littérales `cmd_*`, `musique_*`, `repos_*`, `glace_*`
        // (y compris via `msg(`, `compte_texte`, `if`/`match` ou appels multilignes, F-m2 / C-o1).
        let mut vues = 0usize;
        for source in [
            include_str!("commandes.rs"),
            include_str!("thermique.rs"),
            include_str!("air.rs"),
            include_str!("vetements.rs"),
            include_str!("glace.rs"),
            include_str!("musique.rs"),
            include_str!("serveur.rs"),
        ] {
            let code = source.split("#[cfg(test)]").next().unwrap_or_default();
            for s in code.split('"').skip(1).step_by(2) {
                let est_cle_lot = ["cmd_", "musique_dbg_", "musique_etat_", "musique_coupee_", "musique_muet_", "musique_drapeau_", "musique_motif_", "repos_", "glace_conseil_"]
                    .iter()
                    .any(|p| s.starts_with(p))
                    && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if est_cle_lot {
                    let k = format!("{}{s}", langue::PREFIXE);
                    assert!(fr.contains_key(&k), "fr_fr manque {k}");
                    assert!(en.contains_key(&k), "en_us manque {k}");
                    vues += 1;
                }
            }
        }
        assert!(vues > 100, "trop peu de clés scannées : {vues}");
        // Glace (infobulle) et repos (barre d'action).
        for k in [
            "infobulle.realistic_survival.glace_froid",
            "infobulle.realistic_survival.glace_froid_goutte",
            "message.realistic_survival.glace_conseil_pioche",
            "message.realistic_survival.repos_gueri",
            "message.realistic_survival.repos_bien",
        ] {
            assert!(fr.contains_key(k), "fr_fr manque {k}");
            assert!(en.contains_key(k), "en_us manque {k}");
        }
    }
}
