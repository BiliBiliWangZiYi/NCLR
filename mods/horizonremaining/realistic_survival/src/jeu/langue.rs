//! Les textes du mod dans la langue du joueur (revue E12).
//!
//! Le texte n'existe qu'une fois, dans les fichiers de langue qu'écrit `outils/contenu.py`. Le serveur
//! envoie des clés (`eau::message`) que le jeu du joueur traduit ; le client, qui dessine lui-même le
//! HUD, lit ses textes par `ClientHost::translate` et les garde dans un cache (`client`), refait
//! quand la langue change. Ici aussi, les tables qui donnent la clé d'un nom venu du domaine (saison,
//! phase, ciel, état du corps, stade, groupe d'aliments) : le domaine garde ses noms français pour le
//! journal du serveur.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mod_api::ClientHost;

use crate::domaine::corps::EtatCorps;
use crate::domaine::maladie::{self, Stade};
use crate::domaine::meteo::Ciel;
use crate::domaine::saisons::{Date, Phase, Saison};
use crate::jeu::{etat, format};

/// Le préfixe des messages du mod dans les fichiers de langue.
pub const PREFIXE: &str = "message.realistic_survival.";

/// Les clés que lit le client : celles du HUD et des noms qu'il montre. Une clé oubliée ici se lit
/// par son repli (`repli`) ; le test `chaque_cle_du_client_a_son_texte` les vérifie.
pub const CLES_CLIENT: &[&str] = &[
    "nombre_decimal",
    "hud_pourcent",
    "hud_temperature",
    "hud_corps",
    "hud_en_hausse",
    "hud_en_baisse",
    "hud_ressenti",
    "hud_air",
    "hud_abri_a",
    "hud_abri",
    "hud_sans_abri",
    "hud_vent",
    "hud_vent_tempete",
    "hud_vent_dangereux",
    "hud_mouille",
    "hud_sec",
    "hud_soif",
    "hud_eau",
    "hud_sur_20",
    "hud_malade",
    "hud_malade_avarie",
    "hud_nutrition",
    "hud_nutri_plein",
    "hud_nutri_creux",
    "hud_nutri_bientot",
    "hud_nutri_manque",
    "hud_ciel",
    "hud_saison_titre",
    "hud_saison_jour",
    "hud_medaillon",
    "hud_dernier_jour",
    "hud_encore_un",
    "hud_encore",
    "ciel_anticyclone",
    "ciel_depression",
    "ciel_orage",
    "ciel_brouillard",
    "ciel_nuit_claire",
    "ciel_neige",
    "saison_printemps",
    "saison_ete",
    "saison_automne",
    "saison_hiver",
    "saison_de_printemps",
    "saison_de_ete",
    "saison_de_automne",
    "saison_de_hiver",
    "saison_du_printemps",
    "saison_du_ete",
    "saison_du_automne",
    "saison_du_hiver",
    "corps_mort_froid",
    "corps_hypothermie_severe",
    "corps_hypothermie",
    "corps_frissons",
    "corps_normal",
    "corps_chaud",
    "corps_hyperthermie",
    "corps_coup_de_chaleur",
    "corps_mort_chaud",
    "fievre",
    "fievre_frissons",
    "stade_sain",
    "stade_malaise",
    "stade_gastro",
    "stade_dysenterie",
    "stade_epuisement",
    "groupe_glucides",
    "groupe_proteines",
    "groupe_vegetaux",
    "groupe_graisses",
    // Les conseils (`serveur::Avertissement`) : constat et remède.
    "avert_hypothermie_severe",
    "avert_hypothermie_severe_remede",
    "avert_coup_de_chaleur",
    "avert_coup_de_chaleur_remede",
    "avert_deshydratation",
    "avert_deshydratation_remede",
    "avert_hypothermie",
    "avert_hypothermie_remede",
    "avert_fievre",
    "avert_fievre_remede",
    "avert_hyperthermie",
    "avert_hyperthermie_remede",
    "avert_soif",
    "avert_soif_remede",
    "avert_frissons",
    "avert_frissons_remede",
    "avert_glucides",
    "avert_glucides_remede",
    "avert_proteines",
    "avert_proteines_remede",
    "avert_graisses",
    "avert_graisses_remede",
    // Ce que dit un stade de la maladie quand elle s'aggrave (carte Soif, page Eau).
    "stade_message_malaise",
    "stade_message_gastro",
    "stade_message_dysenterie",
    "stade_message_epuisement",
    // Le carnet : son nom, ses onglets, ses refus, ses notes.
    "carnet_titre",
    "carnet_refus_livre",
    "carnet_refus_etroit",
    "carnet_effets_caches",
    "carnet_touche",
    "carnet_rien",
    "onglet_corps",
    "onglet_eau",
    "onglet_nutrition",
    "onglet_saison",
    // Les pages du carnet.
    "corps_effet_frissons",
    "corps_effet_hypothermie",
    "corps_effet_vie",
    "corps_effet_chaud",
    "corps_effet_hyperthermie",
    "page_mouille",
    "page_ressenti",
    "page_ressenti_dehors",
    "regle_frissons",
    "regle_hypothermie",
    "regle_hypothermie_severe",
    "regle_chaud",
    "regle_hyperthermie",
    "regle_coup_de_chaleur",
    "regle_eau_manque",
    "regle_eau_lenteur",
    "regle_eau_zero",
    "regle_eau_rythme",
    "manque_glucides",
    "manque_proteines",
    "manque_graisses",
    "regle_nutri_sous",
    "regle_nutri_alerte",
    "regle_nutri_coeur",
    "regle_nutri_repetition",
    "regle_cultures_gel",
    "regle_paillage",
    "regle_voile",
    "regle_ombriere",
    "regle_cultures_mort",
    "regle_cultures_paille",
    "regle_cultures_etat",
    "conseil_cultures_gel",
    "conseil_cultures_chaleur",
    "conseil_cultures_hiver",
    "conseil_cultures_automne",
];

// ---------------------------------------------------------------- clés des noms du domaine

/// Le mot de chaque saison dans les clés, dans l'ordre de `Saison::index`.
const SAISONS: [&str; 4] = ["printemps", "ete", "automne", "hiver"];

/// « saison_hiver », « saison_de_hiver » (d'hiver), « saison_du_hiver » (de l'hiver), selon le
/// préfixe : `saison_`, `saison_de_` ou `saison_du_`.
pub fn cle_saison(prefixe: &str, s: Saison) -> String {
    format!("{prefixe}{}", SAISONS[s.index()])
}

/// « date_debut_hiver » : la phase et la saison d'une date (`Date::libelle`, « début de l'hiver »).
pub fn cle_date(d: &Date) -> String {
    let phase = match d.phase {
        Phase::Debut => "debut",
        Phase::Coeur => "coeur",
        Phase::Fin => "fin",
    };
    format!("date_{phase}_{}", SAISONS[d.saison.index()])
}

pub fn cle_ciel(c: Ciel) -> &'static str {
    match c {
        Ciel::Anticyclone => "ciel_anticyclone",
        Ciel::Depression => "ciel_depression",
        Ciel::Orage => "ciel_orage",
        Ciel::Brouillard => "ciel_brouillard",
    }
}

pub fn cle_corps(e: EtatCorps) -> &'static str {
    match e {
        EtatCorps::MortFroid => "corps_mort_froid",
        EtatCorps::HypothermieSevere => "corps_hypothermie_severe",
        EtatCorps::Hypothermie => "corps_hypothermie",
        EtatCorps::Frissons => "corps_frissons",
        EtatCorps::Normal => "corps_normal",
        EtatCorps::Chaud => "corps_chaud",
        EtatCorps::Hyperthermie => "corps_hyperthermie",
        EtatCorps::CoupDeChaleur => "corps_coup_de_chaleur",
        EtatCorps::MortChaud => "corps_mort_chaud",
    }
}

pub fn cle_stade(s: Stade) -> &'static str {
    match s {
        Stade::Saine | Stade::Incubation => "stade_sain",
        Stade::Malaise => "stade_malaise",
        Stade::Gastro => "stade_gastro",
        Stade::Dysenterie => "stade_dysenterie",
        Stade::Epuisement => "stade_epuisement",
    }
}

/// Ce que dit la barre d'action (et la carte Soif, la page Eau) quand la maladie s'aggrave jusqu'à
/// ce stade ; rien pour la santé et l'incubation.
pub fn cle_message_stade(s: Stade) -> Option<&'static str> {
    Some(match s {
        Stade::Saine | Stade::Incubation => return None,
        Stade::Malaise => "stade_message_malaise",
        Stade::Gastro => "stade_message_gastro",
        Stade::Dysenterie => "stade_message_dysenterie",
        Stade::Epuisement => "stade_message_epuisement",
    })
}

/// Ce que dit la barre d'action quand la maladie recule jusqu'à ce stade.
pub fn cle_stade_mieux(s: Stade) -> &'static str {
    match s {
        Stade::Saine | Stade::Incubation => "stade_mieux_sain",
        Stade::Malaise => "stade_mieux_malaise",
        Stade::Gastro => "stade_mieux_gastro",
        Stade::Dysenterie => "stade_mieux_dysenterie",
        Stade::Epuisement => "stade_mieux_epuisement",
    }
}

/// La fièvre telle que le domaine la nomme (`maladie::mot_de_fievre`), en clé.
pub fn cle_fievre(t_corps: f32, fievre: f32) -> Option<&'static str> {
    maladie::mot_de_fievre(t_corps, fievre).map(|_| {
        if maladie::frissons_de_fievre(t_corps, fievre) { "fievre_frissons" } else { "fievre" }
    })
}

/// Les groupes d'aliments, dans l'ordre de `nutrition::GROUPES`.
pub const CLES_GROUPES: [&str; 4] = ["groupe_glucides", "groupe_proteines", "groupe_vegetaux", "groupe_graisses"];

// ---------------------------------------------------------------- textes du client

/// Les textes du client dans une langue, lus une fois par `ClientHost::translate`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Langue {
    textes: HashMap<&'static str, String>,
}

impl Langue {
    /// Lit chaque clé du client par `traduire` (clé complète, préfixe compris) ; une clé que la
    /// langue n'a pas est laissée au repli.
    pub fn depuis(traduire: impl Fn(&str) -> Option<String>) -> Langue {
        let textes = CLES_CLIENT
            .iter()
            .filter_map(|c| traduire(&format!("{PREFIXE}{c}")).map(|t| (*c, t)))
            .collect();
        Langue { textes }
    }

    /// Le texte d'une clé sans argument.
    pub fn texte(&self, cle: &str) -> String {
        self.remplir(cle, &[])
    }

    /// Le texte d'une clé, ses `%s` remplis dans l'ordre ; sans texte, le repli.
    pub fn remplir(&self, cle: &str, args: &[&str]) -> String {
        match self.textes.get(cle) {
            Some(modele) => remplir(modele, args),
            None => repli(cle, args),
        }
    }

    /// Un nombre dans la langue : « 36,9 » en français, « 36.9 » en anglais (clé `nombre_decimal`,
    /// la même que le serveur, `format::nombre_texte`). Sans la clé, la virgule du mod.
    pub fn nombre(&self, v: f32, chiffres: usize) -> String {
        let s = format::decimal(v, chiffres);
        match (s.split_once(','), self.textes.get("nombre_decimal")) {
            (Some((entier, decimales)), Some(modele)) => remplir(modele, &[entier, decimales]),
            _ => s,
        }
    }
}

/// Remplit un modèle des fichiers de langue comme le jeu : `%s` dans l'ordre, `%2$s` par sa place,
/// `%%` pour « % ». Un argument qui manque s'écrit vide.
pub fn remplir(modele: &str, args: &[&str]) -> String {
    let mut sortie = String::with_capacity(modele.len() + 16);
    let mut suivant = 0;
    let mut reste = modele;
    while let Some(i) = reste.find('%') {
        sortie.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        if let Some(r) = apres.strip_prefix('%') {
            sortie.push('%');
            reste = r;
            continue;
        }
        if let Some(r) = apres.strip_prefix('s') {
            sortie.push_str(args.get(suivant).copied().unwrap_or(""));
            suivant += 1;
            reste = r;
            continue;
        }
        let chiffres = apres.bytes().take_while(u8::is_ascii_digit).count();
        if chiffres > 0 && apres[chiffres..].starts_with("$s") {
            let place = apres[..chiffres].parse::<usize>().unwrap_or(0);
            sortie.push_str(place.checked_sub(1).and_then(|k| args.get(k)).copied().unwrap_or(""));
            reste = &apres[chiffres + 2..];
            continue;
        }
        sortie.push('%');
        reste = apres;
    }
    sortie.push_str(reste);
    sortie
}

/// Le repli d'une clé sans texte (fichiers de langue pas régénérés) : ses mots, puis les arguments,
/// « corps 37,4 °C » plutôt que la clé brute du jeu.
fn repli(cle: &str, args: &[&str]) -> String {
    let mots = cle.strip_prefix("hud_").unwrap_or(cle).replace('_', " ");
    std::iter::once(mots.as_str())
        .chain(args.iter().copied().filter(|a| !a.is_empty()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// La langue du client et ce qui la reconnaît.
type Cache = Mutex<Option<(String, Arc<Langue>)>>;

static CLIENT: Cache = Mutex::new(None);

/// Ce qui change avec la langue choisie ou un pack de ressources : le code de la langue du jeu et
/// un texte du mod. Deux lectures par image.
fn signature(traduire: &dyn Fn(&str) -> Option<String>) -> String {
    format!("{:?}|{:?}", traduire("language.code"), traduire(&format!("{PREFIXE}hud_temperature")))
}

/// La langue du cache, refaite quand la signature change.
fn a_jour(cache: &Cache, traduire: &dyn Fn(&str) -> Option<String>) -> Arc<Langue> {
    let s = signature(traduire);
    let mut c = etat::verrou(cache);
    if let Some((vue, langue)) = c.as_ref()
        && *vue == s
    {
        return langue.clone();
    }
    let langue = Arc::new(Langue::depuis(traduire));
    *c = Some((s, langue.clone()));
    langue
}

/// Les textes du client dans la langue du joueur, à lire à chaque image du HUD ou du carnet.
pub fn client(host: &dyn ClientHost) -> Arc<Langue> {
    a_jour(&CLIENT, &|cle| host.translate(cle))
}

/// Pour les tests : les fichiers de langue écrits par `outils/contenu.py`, et le rendu d'un texte
/// du serveur comme le jeu du joueur le ferait.
#[cfg(test)]
pub(crate) mod essais {
    use std::collections::HashMap;

    use mod_api::Text;
    use mod_api::text::TextContent;

    use super::{Langue, remplir};

    pub fn table(langue: &str) -> HashMap<String, String> {
        let chemin = format!("{}/assets/realistic_survival/lang/{langue}.json", env!("CARGO_MANIFEST_DIR"));
        let texte = std::fs::read_to_string(&chemin).unwrap();
        let valeur: mod_api::serde_json::Value = mod_api::serde_json::from_str(&texte).unwrap();
        valeur
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect()
    }

    pub fn francais() -> Langue {
        let t = table("fr_fr");
        Langue::depuis(|k| t.get(k).cloned())
    }

    pub fn anglais() -> Langue {
        let t = table("en_us");
        Langue::depuis(|k| t.get(k).cloned())
    }

    /// Un texte du serveur rendu dans une langue ; une clé absente reste la clé, comme dans le jeu.
    pub fn rendre(t: &Text, langue: &HashMap<String, String>) -> String {
        let mut s = match &t.content {
            TextContent::Literal(l) => l.clone(),
            TextContent::Translatable { key, arguments, .. } => {
                let args: Vec<String> = arguments.iter().map(|a| rendre(a, langue)).collect();
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                remplir(langue.get(key).map_or(key.as_str(), String::as_str), &refs)
            }
            _ => String::new(),
        };
        for enfant in &t.children {
            s.push_str(&rendre(enfant, langue));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_cle_du_client_a_son_texte() {
        for langue in ["fr_fr", "en_us"] {
            let t = essais::table(langue);
            for c in CLES_CLIENT {
                assert!(t.contains_key(&format!("{PREFIXE}{c}")), "{langue} : {c}");
            }
            // Les clés bâties (saisons, dates) existent aussi.
            for s in [Saison::Printemps, Saison::Ete, Saison::Automne, Saison::Hiver] {
                for p in ["saison_", "saison_de_", "saison_du_"] {
                    assert!(CLES_CLIENT.contains(&cle_saison(p, s).as_str()), "{p}{s:?}");
                }
                for jour in [0, 10, 27] {
                    let d = crate::domaine::saisons::date(s.index() as i64 * 28 + jour, 0.5, 28);
                    assert!(t.contains_key(&format!("{PREFIXE}{}", cle_date(&d))), "{langue} : {d:?}");
                }
            }
        }
    }

    #[test]
    fn chaque_stade_de_la_maladie_a_ses_messages() {
        let stades = [Stade::Saine, Stade::Incubation, Stade::Malaise, Stade::Gastro, Stade::Dysenterie, Stade::Epuisement];
        for langue in ["fr_fr", "en_us"] {
            let t = essais::table(langue);
            for s in stades {
                // L'aggravation se lit aussi au client (carte Soif, page Eau) ; le mieux, au serveur.
                if let Some(c) = cle_message_stade(s) {
                    assert!(CLES_CLIENT.contains(&c), "{c}");
                    assert!(t.contains_key(&format!("{PREFIXE}{c}")), "{langue} : {c}");
                }
                let mieux = cle_stade_mieux(s);
                assert!(t.contains_key(&format!("{PREFIXE}{mieux}")), "{langue} : {mieux}");
            }
        }
        assert_eq!(cle_message_stade(Stade::Incubation), None);
        assert_eq!(essais::anglais().texte("stade_message_gastro"), "Gastroenteritis: boiled water and rest. Milk soothes the symptoms.");
    }

    #[test]
    fn chaque_cle_ecrite_dans_le_hud_est_lue_par_le_client() {
        // Les clés passées en clair à `texte` et `remplir` dans les textes du HUD.
        let code = include_str!("hud/textes.rs");
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        let mut vues = 0;
        for appel in [".texte(\"", ".remplir(\""] {
            for morceau in code.split(appel).skip(1) {
                let cle = morceau.split('"').next().unwrap_or_default();
                assert!(CLES_CLIENT.contains(&cle), "{cle} manque à CLES_CLIENT");
                vues += 1;
            }
        }
        assert!(vues > 20, "{vues}");
    }

    #[test]
    fn le_modele_se_remplit_comme_dans_le_jeu() {
        assert_eq!(remplir("Corps %s", &["37 °C"]), "Corps 37 °C");
        assert_eq!(remplir("%s %s %% : en manque", &["Glucides", "12"]), "Glucides 12 % : en manque");
        assert_eq!(remplir("%1$s puis %3$s, %2$s", &["a", "b", "c"]), "a puis c, b");
        assert_eq!(remplir("%s et %s", &["seul"]), "seul et ");
        assert_eq!(remplir("100 % sûr", &[]), "100 % sûr");
        assert_eq!(remplir("fin %", &[]), "fin %");
    }

    #[test]
    fn la_langue_choisit_les_mots_et_la_virgule() {
        let fr = essais::francais();
        let en = essais::anglais();
        assert_eq!(fr.texte("hud_soif"), "Soif");
        assert_eq!(en.texte("hud_soif"), "Thirst");
        assert_eq!(fr.nombre(36.94, 1), "36,9");
        assert_eq!(en.nombre(36.94, 1), "36.9");
        assert_eq!(en.nombre(-12.4, 0), "-12");
        assert_eq!(en.remplir("hud_vent", &["42"]), "wind 42\u{a0}km/h");
        assert_eq!(fr.texte(cle_corps(EtatCorps::Hypothermie)), "hypothermie");
        assert_eq!(en.texte(cle_stade(Stade::Gastro)), "gastroenteritis (2/4)");
    }

    #[test]
    fn sans_texte_le_repli_reste_lisible() {
        let vide = Langue::default();
        assert_eq!(vide.texte("hud_soif"), "soif");
        assert_eq!(vide.remplir("hud_corps", &["37,4 °C"]), "corps 37,4 °C");
        assert_eq!(vide.remplir("hud_nutri_plein", &["", "55"]), "nutri plein 55");
        // Sans `nombre_decimal`, la virgule du mod.
        assert_eq!(vide.nombre(1.2, 1), "1,2");
        // Une clé absente d'une langue partielle tombe aussi au repli, les autres restent.
        let partielle = Langue::depuis(|k| (k == format!("{PREFIXE}hud_soif")).then(|| "Durst".to_string()));
        assert_eq!(partielle.texte("hud_soif"), "Durst");
        assert_eq!(partielle.texte("hud_sec"), "sec");
    }

    #[test]
    fn le_cache_se_refait_quand_la_langue_change() {
        let cache: Cache = Mutex::new(None);
        let fr = essais::table("fr_fr");
        let en = essais::table("en_us");
        let lectures = std::cell::Cell::new(0);
        let par = |t: &HashMap<String, String>, code: &'static str| {
            let t = t.clone();
            let lectures = &lectures;
            move |k: &str| {
                lectures.set(lectures.get() + 1);
                if k == "language.code" { Some(code.to_string()) } else { t.get(k).cloned() }
            }
        };
        let en_francais = par(&fr, "fr_fr");
        assert_eq!(a_jour(&cache, &en_francais).texte("hud_soif"), "Soif");
        let apres_le_remplissage = lectures.get();
        // Même langue : deux lectures (la signature), pas de nouveau remplissage.
        assert_eq!(a_jour(&cache, &en_francais).texte("hud_soif"), "Soif");
        assert_eq!(lectures.get(), apres_le_remplissage + 2);
        // Le joueur passe en anglais : le cache se refait.
        let en_anglais = par(&en, "en_us");
        assert_eq!(a_jour(&cache, &en_anglais).texte("hud_soif"), "Thirst");
        assert_eq!(a_jour(&cache, &en_anglais).nombre(1.5, 1), "1.5");
    }
}
